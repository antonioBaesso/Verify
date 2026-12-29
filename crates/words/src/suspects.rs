//! Suspects in words. The terminal and the report show the same ones.

use verify_core::failures::Part;
use verify_core::suspects::{Confidence, Reason, Suspect};

use crate::errors::show_time;
use crate::{Lang, history};

/// Such as `curl 1-1 -> 2-1`, with `name` deciding how the package and its version are written.
pub fn title(lang: Lang, suspect: &Suspect, name: impl Fn(&str) -> String) -> String {
    let (verb, versions) = history::action(lang, &suspect.change.action);
    let confidence = confidence(lang, suspect.confidence);
    let (package, versions) = (name(&suspect.change.package), name(&versions));
    format!("{package} {versions} ({verb}, {confidence})")
}

pub fn confidence(lang: Lang, confidence: Confidence) -> &'static str {
    match confidence {
        Confidence::High => lang.pick("high confidence", "confiança alta"),
        Confidence::Medium => lang.pick("medium confidence", "confiança média"),
        Confidence::Low => lang.pick("low confidence", "confiança baixa"),
    }
}

pub fn reason(lang: Lang, reason: &Reason, name: impl Fn(&str) -> String) -> String {
    match reason {
        Reason::Owns(Part::Program) => lang
            .pick(
                "the program that failed belongs to this package",
                "o programa que falhou pertence a este pacote",
            )
            .to_owned(),
        Reason::Owns(Part::Unit) => lang
            .pick(
                "the unit that failed belongs to this package",
                "a unidade que falhou pertence a este pacote",
            )
            .to_owned(),
        Reason::Owns(Part::Kernel) => lang
            .pick(
                "the message comes from the kernel, and this is the one running",
                "a mensagem é do kernel, e este é o que está em uso",
            )
            .to_owned(),
        Reason::Owns(Part::Module) => lang
            .pick(
                "what failed loads modules of the kernel, and this is the one running",
                "o que falhou carrega módulos do kernel, e este é o que está em uso",
            )
            .to_owned(),
        Reason::DependencyOf(package) => {
            let package = name(package);
            match lang {
                Lang::En => format!("what failed belongs to {package}, which depends on it"),
                Lang::Pt => format!("o que falhou pertence a {package}, que depende dele"),
            }
        }
        Reason::AfterBoot(minutes) => match lang {
            Lang::En => format!(
                "the error first appeared {minutes} min after the computer started with the change"
            ),
            Lang::Pt => {
                format!("o erro surgiu {minutes} min depois de o computador iniciar com a mudança")
            }
        },
        Reason::AfterRestart(minutes) => match lang {
            Lang::En => format!(
                "the error first appeared {minutes} min after the service started with the change"
            ),
            Lang::Pt => {
                format!("o erro surgiu {minutes} min depois de o serviço iniciar com a mudança")
            }
        },
        Reason::ChangedBefore(time) => {
            let time = show_time(*time);
            match lang {
                Lang::En => format!("it changed earlier, on {time}, and only then took effect"),
                Lang::Pt => format!("a mudança é anterior, de {time}, e só então passou a valer"),
            }
        }
        Reason::NotRestarted => lang
            .pick(
                "less likely: the service did not restart after the change and may still run the old version",
                "menos provável: o serviço não reiniciou depois da mudança e pode estar usando a versão antiga",
            )
            .to_owned(),
        Reason::ManyPackages(count) => match lang {
            Lang::En => format!("less certain: {count} packages changed together"),
            Lang::Pt => format!("menos certo: {count} pacotes mudaram juntos"),
        },
    }
}

pub fn none(lang: Lang) -> &'static str {
    lang.pick("No clear suspect", "Nenhum suspeito claro")
}

pub fn others(lang: Lang, count: usize) -> String {
    let label = lang.pick("Other packages with a link", "Outros pacotes com ligação");
    format!("{label}: {count}")
}
