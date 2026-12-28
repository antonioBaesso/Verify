use std::process::{Command, Output};

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/pacman.log");

fn historico(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_verify"))
        .arg("historico")
        .args(args)
        .output()
        .expect("o binário deve executar")
}

#[test]
fn lista_da_mais_recente_para_a_mais_antiga() {
    let output = historico(&["--detalhes", "--log", FIXTURE]);
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "2026-07-17 14:43  reinstalados: 1  [incompleta]\n    \
         reinstalado  curl 8.21.0-1.1\n\
         2026-07-17 11:35  atualizados: 2\n    \
         atualizado   cdparanoia 10.2-9.1 -> 10.2-10.1\n    \
         atualizado   libnm 1.56.1-1 -> 1.56.1-2\n\
         \nMostrando 2 de 2 transações.\n\
         Linhas do log não reconhecidas: 1.\n"
    );
}

#[test]
fn respeita_o_limite() {
    let output = historico(&["-n", "1", "--log", FIXTURE]);
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("reinstalados: 1"));
    assert!(!text.contains("atualizados: 2"));
    assert!(text.contains("Mostrando 1 de 2 transações."));
}

#[test]
fn log_inexistente_falha_com_mensagem() {
    let output = historico(&["--log", "/nao/existe.log"]);
    assert!(!output.status.success());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("/nao/existe.log")
    );
}
