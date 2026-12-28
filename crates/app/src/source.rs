//! Asks for the data outside the thread of the window, so it never freezes.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use gtk::{gio, glib};
use verify_collector::{
    Analysis, Error, Store, Summary, analyze, default_path, hide, pacman_log, parse_time, redactor,
    timer_enabled,
};
use verify_core::sharing::Hide;
use verify_words::{Lang, errors};

/// One at a time: two pages must not collect together.
static BUSY: Mutex<()> = Mutex::new(());

/// What every page needs to know.
#[derive(Clone)]
pub struct Context {
    pub lang: Lang,
    pub log: PathBuf,
}

pub enum Problem {
    NoChange,
    NoHome,
    Stopped,
    Log(PathBuf, Error),
    History(Error),
}

impl From<Error> for Problem {
    fn from(error: Error) -> Self {
        Self::History(error)
    }
}

impl Problem {
    pub fn text(&self, lang: Lang) -> String {
        let text = match self {
            Self::NoChange => lang.pick(
                "The pacman log shows no change. Choose a period.",
                "O log do pacman não mostra nenhuma mudança. Escolha um período.",
            ),
            Self::NoHome => lang.pick(
                "Could not find your home folder.",
                "Não encontrei a sua pasta pessoal.",
            ),
            Self::Stopped => lang.pick(
                "Something went wrong inside Verify.",
                "Algo deu errado dentro do Verify.",
            ),
            Self::Log(path, error) => {
                return format!("{}: {}", path.display(), errors::explain(lang, error));
            }
            Self::History(error) => {
                let place = lang.pick("Could not use the history", "Não consegui usar o histórico");
                return format!("{place}: {}", errors::explain(lang, error));
            }
        };
        text.to_owned()
    }
}

pub struct Loaded {
    pub analysis: Analysis,
    /// When the last change was and how many packages it touched.
    pub last_change: Option<(i64, usize)>,
}

/// `None` in `since` means the last change.
pub fn load(log: &Path, since: Option<i64>) -> Result<Loaded, Problem> {
    let history = pacman_log::read(log).map_err(|error| Problem::Log(log.to_owned(), error))?;
    let last_change = history.last_change().and_then(|change| {
        let time = parse_time(&change.started_at)?;
        Some((time, change.changes.len()))
    });
    let since = since.or(last_change.map(|(time, _)| time));
    let since = since.ok_or(Problem::NoChange)?;
    // First of all: without knowing whose name to hide, nothing is kept.
    let redactor = redactor()?;
    let mut store = Store::open(&path()?, now())?;
    let analysis = analyze(&mut store, &redactor, history, since, now())?;
    Ok(Loaded {
        analysis,
        last_change,
    })
}

/// What cleans the report before it is shown.
pub fn cleaner() -> Result<Hide, Problem> {
    Ok(hide()?)
}

pub struct Data {
    pub path: String,
    /// Nothing inside if there is no history yet.
    pub summary: Result<Option<Summary>, Problem>,
    /// `None` if it is not known.
    pub timer: Option<bool>,
}

pub fn data() -> Result<Data, Problem> {
    let path = path()?;
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let inside = home.and_then(|home| path.strip_prefix(home).ok().map(Path::to_owned));
    let shown = inside.map_or_else(
        || path.display().to_string(),
        |path| format!("~/{}", path.display()),
    );
    // Looking at the data does not create it.
    let summary = match path.exists() {
        true => Store::open(&path, now()).and_then(|store| store.summary().map(Some)),
        false => Ok(None),
    };
    Ok(Data {
        path: shown,
        summary: summary.map_err(Problem::from),
        timer: timer_enabled().unwrap_or(None),
    })
}

/// Answers false if there was nothing.
pub fn delete() -> Result<bool, Problem> {
    Ok(Store::delete(&path()?).map_err(Error::from)?)
}

/// Runs `work` in another thread and gives the answer to `then` in this one.
pub fn ask<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Problem> + Send + 'static,
    then: impl FnOnce(Result<T, Problem>) + 'static,
) {
    glib::spawn_future_local(async move {
        let work = move || {
            let _turn = BUSY.lock().unwrap_or_else(PoisonError::into_inner);
            work()
        };
        let answer = gio::spawn_blocking(work).await;
        then(answer.unwrap_or(Err(Problem::Stopped)));
    });
}

/// Tells the last question from the ones before, whose answers no longer matter.
#[derive(Clone, Default)]
pub struct Turn(Rc<std::cell::Cell<u32>>);

impl Turn {
    pub fn start(&self) -> u32 {
        self.0.set(self.0.get().wrapping_add(1));
        self.0.get()
    }

    pub fn is_current(&self, turn: u32) -> bool {
        self.0.get() == turn
    }
}

fn path() -> Result<PathBuf, Problem> {
    default_path().ok_or(Problem::NoHome)
}

pub fn now() -> i64 {
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs());
    i64::try_from(time).unwrap_or(i64::MAX)
}
