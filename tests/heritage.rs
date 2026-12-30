//! Un descripteur que Lydite a reçu ouvert de celui qui l'a lancé n'arrive ni à la preuve, sous le mur natif ou sous
//! srt ou sans mur, ni au filtre réseau, ni à la main. Le témoin est un fichier de l'essai, sans valeur, ouvert sur
//! trois descripteurs ; de faux programmes notent ce qu'ils ont d'ouvert. Le vrai mur n'est pas joué. Linux seulement :
//! les descripteurs se lisent dans `/proc`.
#![cfg(target_os = "linux")]

#[path = "bancs/mur_entier.rs"]
#[allow(dead_code)]
mod banc;

use banc::{Banc, chauffer, dit};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Le nom du fichier témoin.
const TEMOIN: &str = "temoin-legue";

/// Ouvre un fichier (premier argument) sur les descripteurs 8 en écriture, 4095 (ou le plus haut permis) et 3 en
/// lecture, et un tuyau sur le 24, tous transmis, puis devient la commande qui suit. Le 3, le plus courant, vient en
/// dernier : l'ouverture d'avant peut l'avoir pris.
const LEGUER: &str = "import os, resource, sys
dur = resource.getrlimit(resource.RLIMIT_NOFILE)[1]
haut = 4096 if dur < 0 else min(dur, 4096)
resource.setrlimit(resource.RLIMIT_NOFILE, (haut, dur))
os.dup2(os.pipe()[0], 24)
for numero, mode in ((8, os.O_WRONLY | os.O_APPEND), (haut - 1, os.O_RDONLY), (3, os.O_RDONLY)):
    os.dup2(os.open(sys.argv[1], mode), numero)
    os.set_inheritable(numero, True)
os.execv(sys.argv[2], sys.argv[2:])";

/// Pose dans `releves` un faux de ce nom, qui note ce qu'il a d'ouvert puis joue `suite`. Rend son chemin.
fn poser(releves: &Path, nom: &str, suite: &str) -> String {
    let chemin = releves.join(nom);
    let note = format!("{{ echo \"== {nom} $1\"; /bin/ls -l \"/proc/$$/fd\"; }} >> '{}/notes.txt'", releves.display());
    fs::write(&chemin, format!("#!/bin/sh\n{note}\n{suite}\n")).unwrap();
    fs::set_permissions(&chemin, fs::Permissions::from_mode(0o755)).unwrap();
    chauffer(&chemin);
    chemin.display().to_string()
}

/// Un banc dont chaque faux note, avant de jouer son rôle, les descripteurs qu'il a d'ouverts.
struct Legs {
    banc: Banc,
    releves: PathBuf,
}

impl Legs {
    fn neuf() -> Legs {
        let mut banc = Banc::neuf();
        let releves = banc.racine.join("r");
        fs::create_dir(&releves).unwrap();
        fs::write(banc.racine.join(TEMOIN), "sans valeur\n").unwrap();
        let faux = banc.racine.join("faux");
        for (variable, nom, suite) in [
            ("LYDITE_BWRAP", "bwrap", format!("exec '{}' \"$@\"", faux.join("bwrap").display())),
            ("LYDITE_RESEAU", "lydite-reseau", format!("exec '{}' \"$@\"", faux.join("lydite-reseau").display())),
            // `srt --settings <fichier> sh -c <preuve>` : sans mur, la preuve seule.
            ("LYDITE_SRT", "srt", "[ \"$1\" = --settings ] || exit 0\nshift 2\nexec \"$@\"".to_string()),
            // Une main qui échoue tout de suite.
            ("LYDITE_CLAUDE", "claude", "exit 1".to_string()),
        ] {
            banc.donnees.insert(variable.into(), poser(&releves, nom, &suite));
        }
        Legs { banc, releves }
    }

    /// Cette commande, lancée dans le dépôt du banc avec ce fichier du banc ouvert.
    fn leguer(&self, fichier: &str, programme: &str, args: &[&str]) -> Output {
        let mut commande = Command::new("python3");
        commande.args(["-c", LEGUER]).arg(self.banc.racine.join(fichier)).arg(programme).args(args);
        commande.current_dir(self.banc.racine.join("depot")).env_clear().envs(&self.banc.donnees).output().unwrap()
    }

    fn lydite(&self, args: &[&str]) -> Output {
        self.leguer(TEMOIN, env!("CARGO_BIN_EXE_lydite"), args)
    }

    /// Accepte ce profil, puis repart d'un carnet vide.
    fn accepter(&self, profil: &str) {
        fs::write(self.banc.racine.join("l").join("profils").join("p.profil"), profil).unwrap();
        let accepte = self.lydite(&["accept", "p"]);
        assert_eq!(accepte.status.code(), Some(0), "{}", dit(&accepte));
        let _ = fs::remove_file(self.releves.join("notes.txt"));
    }

    /// Ce que chaque faux a noté : (son nom et son premier argument, ses descripteurs).
    fn notes(&self) -> Vec<(String, String)> {
        let notes = fs::read_to_string(self.releves.join("notes.txt")).unwrap_or_default();
        let une = |note: &str| {
            let (nom, ouverts) = note.split_once('\n').unwrap();
            (nom.to_string(), ouverts.to_string())
        };
        notes.split("== ").skip(1).map(une).collect()
    }

    /// Répète le plan du banc sous ce profil, et rend les notes.
    fn repeter(&self, profil: &str) -> Vec<(String, String)> {
        self.accepter(profil);
        let plan = self.banc.racine.join("p.plan");
        let reference = &self.banc.reference;
        let sortie = self.lydite(&["rehearse", "p", "--plan", &plan.to_string_lossy(), "--reference", reference]);
        assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
        self.notes()
    }
}

/// Les notes, sans la première : l'épreuve `bwrap --version`, lancée hors de tout mur, reçoit encore le témoin. Elle le
/// montre donc : un faux voit bien ce que Lydite transmet, et son absence des autres notes dit quelque chose.
fn sans_l_epreuve(notes: &[(String, String)]) -> &[(String, String)] {
    let (nom, ouverts) = &notes[0];
    assert_eq!(nom, "bwrap --version");
    let vus = (ouverts.matches(TEMOIN).count(), ouverts.matches(" 24 -> pipe:").count());
    assert_eq!(vus, (3, 1), "l'épreuve ne montre pas le témoin :\n{ouverts}");
    &notes[1..]
}

/// Aucune de ces notes ne montre le témoin, et chacune montre au moins l'entrée du faux : elle a bien été prise.
fn sans_le_temoin(notes: &[(String, String)]) {
    for (nom, ouverts) in notes {
        assert!(ouverts.contains(" 0 -> "), "{nom} n'a rien noté : {ouverts}");
        assert!(!ouverts.contains(TEMOIN), "{nom} a reçu le témoin :\n{ouverts}");
        assert!(!ouverts.contains(" 24 -> "), "{nom} a reçu le tuyau :\n{ouverts}");
    }
}

/// Combien de notes viennent de ce faux.
fn combien(notes: &[(String, String)], debut: &str) -> usize {
    notes.iter().filter(|(nom, _)| nom.starts_with(debut)).count()
}

#[test]
fn sans_lydite_le_temoin_se_transmet_bien() {
    let legs = Legs::neuf();
    let vu = legs.leguer(TEMOIN, "/bin/ls", &["-l", "/proc/self/fd"]);
    let ouverts = String::from_utf8_lossy(&vu.stdout).into_owned();
    assert_eq!((ouverts.matches(TEMOIN).count(), ouverts.matches(" 24 -> pipe:").count()), (3, 1), "{}", dit(&vu));
}

#[test]
fn la_preuve_sous_le_mur_natif_ne_recoit_pas_le_temoin() {
    let legs = Legs::neuf();
    for profil in [legs.banc.claude(""), legs.banc.entier("")] {
        let notes = legs.repeter(&profil);
        // Quatre rejeux, deux `bwrap` chacun.
        assert_eq!((combien(&notes, "bwrap --new-session"), combien(&notes, "bwrap --bind")), (4, 4), "{notes:?}");
        sans_le_temoin(sans_l_epreuve(&notes));
    }
}

#[test]
fn le_filtre_reseau_ne_recoit_pas_le_temoin() {
    let legs = Legs::neuf();
    for profil in [legs.banc.claude("reseau = exemple.test\n"), legs.banc.entier("reseau = exemple.test\n")] {
        let notes = legs.repeter(&profil);
        assert_eq!((combien(&notes, "lydite-reseau filtre"), combien(&notes, "lydite-reseau relais")), (4, 4));
        sans_le_temoin(sans_l_epreuve(&notes));
    }
}

#[test]
fn la_preuve_sous_srt_ne_recoit_pas_le_temoin() {
    let legs = Legs::neuf();
    let notes = legs.repeter("sorte = claude\nmur = exige\n");
    assert_eq!(combien(&notes, "srt --settings"), 4, "{notes:?}");
    sans_le_temoin(&notes);
}

#[test]
fn la_main_ne_recoit_pas_le_temoin() {
    // Sans plan ni preuve, et sous un mur seulement demandé : aucune preuve ni aucun filtre ne se lance avant la main,
    // qui aurait déjà fait marquer le témoin.
    let legs = Legs::neuf();
    legs.accepter("sorte = claude\nmur = demande\n");
    let sortie = legs.lydite(&["launch", "p", "Change a."]);
    let notes = legs.notes();
    assert!(combien(&notes, "claude ") >= 1, "aucune main n'est partie : {}", dit(&sortie));
    sans_le_temoin(&notes);
}

#[test]
fn la_preuve_sans_mur_ne_recoit_pas_le_temoin() {
    let legs = Legs::neuf();
    let plan = legs.banc.racine.join("p.plan");
    let notes = legs.releves.join("notes.txt");
    let preuve = format!("{{ echo '== preuve'; ls -l /proc/self/fd; }} >> '{}'", notes.display());
    let texte = fs::read_to_string(&plan).unwrap();
    fs::write(&plan, texte.replace("preuve : exit 0", &format!("preuve : {preuve}"))).unwrap();
    let notes = legs.repeter("sorte = claude\nmur = demande\n");
    assert_eq!((notes.len(), combien(&notes, "preuve")), (3, 3), "{notes:?}");
    sans_le_temoin(&notes);
}

#[test]
fn un_git_de_lydite_ne_le_recoit_plus_apres_le_premier_lancement() {
    let mut legs = Legs::neuf();
    let path = legs.banc.donnees["PATH"].clone();
    poser(&legs.releves, "git", &format!("PATH='{path}' exec git \"$@\""));
    legs.banc.donnees.insert("PATH".into(), format!("{}:{path}", legs.releves.display()));
    let notes = legs.repeter("sorte = claude\nmur = exige\n");
    let premier = notes.iter().position(|(nom, _)| nom == "srt --settings").unwrap();
    let (avant, apres) = notes.split_at(premier);
    assert!(avant.iter().any(|(nom, ouverts)| nom.starts_with("git ") && ouverts.contains(TEMOIN)), "{avant:?}");
    assert!(combien(apres, "git ") > 0, "{apres:?}");
    sans_le_temoin(apres);
}

#[test]
fn lydite_garde_ouvert_ce_qu_il_a_recu() {
    // Un plan donné par un descripteur, comme `--plan <(…)` : il se lit après l'épreuve du mur, qui a déjà lancé.
    let legs = Legs::neuf();
    legs.accepter(&legs.banc.claude(""));
    let args = ["rehearse", "p", "--plan", "/dev/fd/3", "--reference", &legs.banc.reference];
    let sortie = legs.leguer("p.plan", env!("CARGO_BIN_EXE_lydite"), &args);
    assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
    assert_eq!(combien(&legs.notes(), "bwrap --new-session"), 4);
}
