//! Un programme qu'une preuve a laissé et que la mise à mort frappe ne meurt pas à l'instant : Lydite lui laisse un
//! délai avant de dire que le coup a échoué. Joué sur le binaire par `lydite rehearse`, avec un faux `kill` qui frappe
//! 200 ms plus tard et rend un échec : le délai d'une seconde le couvre, et la preuve reste verte. Sans cargo, sans
//! `claude`, sans srt et sans réseau. Sous Linux seulement : ailleurs, rien ne se tue après une preuve.
#![cfg(target_os = "linux")]

use std::fs;
use std::process::{Command, Output};

/// Le faux `kill` : le coup part 200 ms plus tard, et le code dit déjà un échec, comme quand l'un des processus visés
/// est mort de lui-même entre le relevé et le coup. `kill` est ici celui de la coquille.
const FAUX_KILL: &str = "#!/bin/sh\necho \"$@\" >> \"$0.coups\"\n(sleep 0.2; kill \"$@\") > /dev/null 2>&1 &\nexit 1\n";

fn dit(sortie: &Output) -> String {
    let (dit, erreur) = (String::from_utf8_lossy(&sortie.stdout), String::from_utf8_lossy(&sortie.stderr));
    format!("code {:?}\nstdout : {dit}\nstderr : {erreur}", sortie.status.code())
}

#[test]
fn une_preuve_reste_verte_quand_ce_qu_elle_a_laisse_met_un_instant_a_mourir() {
    let dir = std::env::temp_dir().join(format!("lydite-mort-lente-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    for dossier in ["depot", "lydite/profils", "bin"] {
        fs::create_dir_all(dir.join(dossier)).unwrap();
    }
    // `install` écrit une copie : aucun autre essai n'en tient le descripteur d'écriture à son `exec`.
    fs::write(dir.join("kill"), FAUX_KILL).unwrap();
    let pose = Command::new("install").args(["-m", "755"]).arg(dir.join("kill")).arg(dir.join("bin/kill")).status();
    assert!(pose.unwrap().success());
    let jouer = |programme: &str, args: &[&str]| {
        let mut commande = Command::new(programme);
        for (nom, _) in std::env::vars_os() {
            let lu = nom.to_string_lossy().to_uppercase();
            if ["LYDITE_", "CARGO_", "GIT_", "XDG_", "GH_"].iter().any(|debut| lu.starts_with(debut)) {
                commande.env_remove(&nom);
            }
        }
        let leurre = dir.join("leurre");
        commande.args(args).current_dir(dir.join("depot")).env("HOME", &leurre).env("CLAUDE_CONFIG_DIR", &leurre);
        commande.env("LYDITE_DOSSIER", dir.join("lydite"));
        commande.env("PATH", format!("{}:{}", dir.join("bin").display(), std::env::var("PATH").unwrap()));
        commande.output().unwrap()
    };
    let git = |args: &[&str]| {
        let sortie = jouer("git", &[&["-c", "user.name=t", "-c", "user.email=t@t"], args].concat());
        assert!(sortie.status.success(), "git {args:?} : {}", dit(&sortie));
        String::from_utf8_lossy(&sortie.stdout).trim().to_string()
    };
    git(&["init", "-q", "-b", "main"]);
    fs::write(dir.join("depot/a.txt"), "vieux\n").unwrap();
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", "base"]);
    let base = git(&["rev-parse", "HEAD"]);
    fs::write(dir.join("depot/a.txt"), "neuf\n").unwrap();
    git(&["commit", "-q", "-a", "-m", "a"]);
    let reference = git(&["rev-parse", "HEAD"]);
    git(&["checkout", "-q", "--detach", &base]);
    fs::write(dir.join("lydite/profils/libre.profil"), "sorte = claude\nmur = demande\n").unwrap();
    // La preuve laisse un programme en marche dans sa copie, puis réussit.
    let plan =
        "plan 1\nobjectif : un essai\npreuve : sleep 300 > /dev/null 2>&1 &\n\ntache a\nfichiers : a.txt\n    a\n";
    fs::write(dir.join("essai.plan"), plan).unwrap();
    let lydite = env!("CARGO_BIN_EXE_lydite");
    let accord = jouer(lydite, &["accept", "libre"]);
    assert_eq!(accord.status.code(), Some(0), "{}", dit(&accord));
    let plan = dir.join("essai.plan").display().to_string();
    let sortie = jouer(lydite, &["rehearse", "libre", "--plan", &plan, "--reference", &reference]);
    let coups = fs::read_to_string(dir.join("bin/kill.coups")).unwrap_or_default();
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
    // La base, le travail de la tâche, puis la fusion : trois preuves, trois coups que le faux a reçus.
    assert_eq!(coups.lines().count(), 3, "{coups}{}", dit(&sortie));
}
