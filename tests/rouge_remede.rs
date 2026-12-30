//! Le rouge d'abord dit son remède, et le remède marche, joué sur le binaire : un fichier que deux essais lisent se
//! nomme sur leurs deux lignes, au plan (`red`) comme dans la réponse d'une main (`RED:`) ; un essai ne se nomme que
//! sur une ; et un message qui propose un geste propose celui qui passe. Sans cargo, sans vrai `claude`, sans srt et
//! sans réseau : le profil demande le mur sans l'exiger, et les preuves sont des `git grep`, que `cmd` et `sh` lisent
//! de même.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

const ESSAIS: [&str; 2] = ["essai-1.txt", "essai-2.txt"];
const DONNEE: &str = "donnee.txt";

/// Un dépôt dont les fichiers disent `vieux`, son commit de base, et un dossier de Lydite au profil `libre` accepté.
struct Essai {
    dir: PathBuf,
    base: String,
}

impl Essai {
    fn neuf(nom: &str) -> Essai {
        let dir = std::env::temp_dir().join(format!("lydite-remede-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("depot")).unwrap();
        fs::create_dir_all(dir.join("lydite").join("profils")).unwrap();
        let mut essai = Essai { dir, base: String::new() };
        essai.git(&["init", "-q", "-b", "main"]);
        essai.commit(
            "base",
            &[("a.txt", "vieux\n"), (ESSAIS[0], "vieux\n"), (ESSAIS[1], "vieux\n"), (DONNEE, "vieux\n")],
        );
        essai.base = essai.git(&["rev-parse", "HEAD"]);
        fs::write(essai.dir.join("lydite").join("profils").join("libre.profil"), "sorte = claude\nmur = demande\n")
            .unwrap();
        let sortie = essai.lydite().args(["accept", "libre"]).output().unwrap();
        assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
        essai
    }

    fn commit(&self, titre: &str, fichiers: &[(&str, &str)]) {
        for (fichier, contenu) in fichiers {
            fs::write(self.dir.join("depot").join(fichier), contenu).unwrap();
        }
        self.git(&["add", "-A"]);
        self.git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", titre]);
    }

    fn git(&self, args: &[&str]) -> String {
        let mut commande = Command::new("git");
        let sortie = self.a_part(&mut commande).args(args).output().unwrap();
        assert!(sortie.status.success(), "git {args:?} : {}", dit(&sortie));
        String::from_utf8_lossy(&sortie.stdout).trim().to_string()
    }

    /// La commande, dans le dépôt, sans ce que l'environnement de qui lance l'essai lui ferait lire.
    fn a_part<'c>(&self, commande: &'c mut Command) -> &'c mut Command {
        for (nom, _) in std::env::vars_os() {
            let lu = nom.to_string_lossy().to_uppercase();
            if ["LYDITE_", "CARGO_", "GIT_", "XDG_", "GH_"].iter().any(|debut| lu.starts_with(debut)) {
                commande.env_remove(&nom);
            }
        }
        let leurre = self.dir.join("leurre");
        commande.current_dir(self.dir.join("depot")).env("HOME", &leurre).env("USERPROFILE", &leurre);
        commande.env("CLAUDE_CONFIG_DIR", leurre.join("claude"))
    }

    fn lydite(&self) -> Command {
        let mut commande = Command::new(env!("CARGO_BIN_EXE_lydite"));
        self.a_part(&mut commande)
            .env("LYDITE_DOSSIER", self.dir.join("lydite"))
            .env("LYDITE_CLAUDE", self.dir.join("claude"));
        commande
    }

    /// Écrit le plan d'une tâche `a` de cette `preuve`, avec ces lignes `red`, et rend son chemin.
    fn plan(&self, preuve: &str, rouges: &[&str]) -> PathBuf {
        let rouges: String = rouges.iter().map(|essai| format!("red : {essai}\n")).collect();
        let plan = format!(
            "plan 1\nobjectif : un essai\npreuve : git grep -q -e . -- a.txt\n\ntache a\n\
             fichiers : fix.txt {} {DONNEE}\npreuve : {preuve}\n{rouges}    Change fix.txt.\n",
            ESSAIS.join(" ")
        );
        fs::write(self.dir.join("essai.plan"), plan).unwrap();
        self.dir.join("essai.plan")
    }

    /// `lydite rehearse libre` sur ce plan ; la référence change les deux essais, leur donnée et le correctif. Rend le
    /// code, puis stdout et stderr, dont les fins de ligne sont `\n`.
    fn repeter(&self, preuve: &str, rouges: &[&str]) -> (Option<i32>, String) {
        self.git(&["checkout", "-q", "--detach", &self.base]);
        self.commit("a", &[(ESSAIS[0], "neuf\n"), (ESSAIS[1], "neuf\n"), (DONNEE, "neuf\n"), ("fix.txt", "neuf\n")]);
        let reference = self.git(&["rev-parse", "HEAD"]);
        self.git(&["checkout", "-q", "--detach", &self.base]);
        let mut commande = self.lydite();
        commande.args(["rehearse", "libre", "--reference", &reference, "--plan"]).arg(self.plan(preuve, rouges));
        let sortie = commande.output().unwrap();
        (sortie.status.code(), dit(&sortie).replace("\r\n", "\n"))
    }
}

impl Drop for Essai {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn dit(sortie: &Output) -> String {
    let (dit, erreur) = (String::from_utf8_lossy(&sortie.stdout), String::from_utf8_lossy(&sortie.stderr));
    format!("code {:?}\nstdout : {dit}\nstderr : {erreur}", sortie.status.code())
}

/// Une preuve qui réussit si `fichier` porte `texte`. `--untracked` : dans son bac, un fichier neuf n'est pas suivi.
fn porte(texte: &str, fichier: &str) -> String {
    format!("git grep --untracked -q -e {texte} -- {fichier}")
}

/// Une preuve où chaque essai ne montre rien sans sa donnée : elle passe avec le correctif, avec l'ancienne donnée, ou
/// sans aucun essai neuf.
fn preuve_a_donnee() -> String {
    let anciens = format!("({} && {})", porte("vieux", ESSAIS[0]), porte("vieux", ESSAIS[1]));
    format!("{} || {} || {anciens}", porte("neuf", "fix.txt"), porte("vieux", DONNEE))
}

const LIGNES: [&str; 2] = ["essai-1.txt donnee.txt", "essai-2.txt donnee.txt"];

/// Ce que Lydite dit de deux essais qui ont chacun rougi avec la donnée qu'ils lisent tous deux.
const CHACUN_SEUL: &str = "each test fails alone too: essai-1.txt, donnee.txt; essai-2.txt, donnee.txt";

#[test]
fn une_donnee_que_deux_essais_lisent_se_nomme_sur_leurs_deux_lignes() {
    let essai = Essai::neuf("donnee");
    // Sur la ligne du premier seulement, elle manque au second, qui ne rougit pas : le message dit où la nommer.
    let (code, lignes) = essai.repeter(&preuve_a_donnee(), &[LIGNES[0], ESSAIS[1]]);
    assert_eq!(code, Some(1), "{lignes}");
    let dite = "the proof passes on the base plus only essai-2.txt: this test does not fail there ";
    let remede = ". Each test must fail there alone: name what a test reads after it, on the same line, even when \
                  another test reads it too\n";
    assert!(lignes.contains(dite) && lignes.contains(remede), "{lignes}");
    assert!(!lignes.contains("on its own line"), "se lit à l'envers : {lignes}");
    // Nommée sur les deux, chacun rougit seul ; la liste des fichiers ne la redit pas.
    let (code, lignes) = essai.repeter(&preuve_a_donnee(), &LIGNES);
    assert_eq!(code, Some(0), "{lignes}");
    let dite = format!(
        "\na: red first, with only essai-1.txt, donnee.txt, essai-2.txt, then with each `red` line alone:\n  \
         {CHACUN_SEUL}\n"
    );
    assert!(lignes.contains(&dite), "{lignes}");
}

#[test]
fn un_essai_ne_se_nomme_que_sur_une_ligne() {
    // Le premier fichier d'une ligne est un essai : sur une autre ligne, il rougirait à la place de ce qu'elle nomme.
    let essai = Essai::neuf("une-ligne");
    for (lignes, redit) in [
        (["essai-1.txt", "essai-2.txt essai-1.txt"], ESSAIS[0]),
        (["essai-1.txt essai-2.txt", "essai-2.txt"], ESSAIS[1]),
        (["essai-1.txt donnee.txt", "essai-1.txt"], ESSAIS[0]),
    ] {
        let (code, sortie) = essai.repeter(&preuve_a_donnee(), &lignes);
        assert_eq!(code, Some(2), "{lignes:?} : {sortie}");
        assert!(sortie.contains("lydite : 6018 ") && sortie.contains(redit), "{lignes:?} : {sortie}");
        let correction = "a test is named on one line only, and a file that several tests read goes on each of theirs";
        assert!(sortie.contains(correction), "{lignes:?} : {sortie}");
    }
}

#[test]
fn un_programme_introuvable_sur_une_seule_ligne_dit_de_mettre_les_deux_essais_ensemble() {
    // `sh essai-1 && sh essai-2` : le premier manque quand le second se rejoue seul, et la coquille rend 127, ou 126.
    for code_rendu in [127, 126] {
        let essai = Essai::neuf(&format!("code-{code_rendu}"));
        let manque = format!("({} && exit {code_rendu})", porte("vieux", ESSAIS[0]));
        let preuve = format!("{} || {manque}", porte("neuf", "fix.txt"));
        let (code, lignes) = essai.repeter(&preuve, &ESSAIS);
        assert_eq!(code, Some(1), "{lignes}");
        let dite = format!(
            "\na: red: red first: the proof replayed on the base plus only essai-2.txt ended with code {code_rendu}, "
        );
        let remede = "make the test itself fail, with `|| exit 1` for example; if it is the test of another line, \
                      name both tests on one line: ";
        assert!(lignes.contains(&dite) && lignes.contains(remede), "{lignes}");
        // Le remède : une ligne, un rejeu.
        let (code, lignes) = essai.repeter(&preuve, &[&ESSAIS.join(" ")]);
        assert_eq!(code, Some(0), "{lignes}");
        // Au rejeu avec tous les fichiers, aucun essai ne manque : ce remède-là n'est pas dit.
        let preuve = format!("{} || exit {code_rendu}", porte("neuf", "fix.txt"));
        let (code, lignes) = essai.repeter(&preuve, &ESSAIS);
        assert_eq!(code, Some(1), "{lignes}");
        let dite = format!("on the base plus only essai-1.txt, essai-2.txt ended with code {code_rendu}, ");
        assert!(lignes.contains(&dite) && lignes.contains("with `|| exit 1` for example: "), "{lignes}");
    }
}

/// La main nomme elle-même ses essais (`red : declared`), par une vague. Sous Unix seulement : la fausse main est un
/// script `sh`, qui rend à Lydite les réglages qu'il lui passe.
#[cfg(unix)]
mod main_qui_nomme {
    use super::*;

    /// La fausse main : elle garde sa consigne dans `consigne`, écrit `neuf` dans les deux essais, leur donnée et le
    /// correctif, et finit verte sur la réponse que porte `reponse`, du texte de chaîne JSON.
    const FAUSSE_MAIN: &str = r#"#!/bin/sh
ici=$(dirname "$0")
while [ $# -gt 0 ]; do
  case $1 in --settings) reglages=$2 ;; --model) modele=$2 ;; esac
  shift
done
repondre() {
  printf '{"type":"control_response","response":{"subtype":"success","request_id":"%s","response":%s}}\n' "$1" "$2"
}
regles() {
  regle='{"behavior":"'$1'","source":"flagSettings","rule":&}'
  printf '%s' "$reglages" | sed 's/.*"'$1'":\[\([^]]*\)\].*/\1/; s/"[^"]*"/'"$regle"'/g'
}
source='[{"source":"flagSettings"}]'
repondre get_settings '{"applied":{"model":"'$modele'"},"effective":'"$reglages"',"sources":'"$source"'}'
repondre list_permission_rules '{"state":{"rules":['"$(regles allow),$(regles deny)"']}}'
repondre get_hooks_listing '{"policy":{"allDisabled":true}}'
repondre get_sandbox_dialog '{"enabled":false}'
cat > "$ici/consigne"
for fichier in essai-1.txt essai-2.txt donnee.txt fix.txt; do echo neuf > $fichier; done
echo '{"type":"system","subtype":"init","tools":["Bash"],"mcp_servers":[],"permissionMode":"acceptEdits"}'
printf '{"type":"result","subtype":"success","is_error":false,"result":"%s"}\n' "$(cat "$ici/reponse")"
"#;

    impl Essai {
        /// `lydite launch libre` sur une tâche `red : declared` dont la main finit sur ces `lignes`. Rend le code et ce
        /// que Lydite a dit ; la consigne de sa dernière main reste dans `consigne`.
        fn lancer(&self, lignes: &str) -> (Option<i32>, String) {
            let (source, main) = (self.dir.join("claude.source"), self.dir.join("claude"));
            fs::write(&source, FAUSSE_MAIN).unwrap();
            // `install` écrit une copie : aucun autre essai n'en tient le descripteur d'écriture à son `exec`.
            assert!(Command::new("install").args(["-m", "755"]).args([source, main]).status().unwrap().success());
            fs::write(self.dir.join("reponse"), lignes.replace('\n', "\\n")).unwrap();
            let plan = self.plan(&preuve_a_donnee(), &["declared"]);
            let sortie = self.lydite().args(["launch", "libre", "--plan"]).arg(plan).output().unwrap();
            (sortie.status.code(), dit(&sortie))
        }
    }

    #[test]
    fn elle_nomme_aussi_une_donnee_sur_la_ligne_de_chaque_essai_qui_la_lit() {
        let essai = Essai::neuf("main-donnee");
        let (code, sortie) = essai.lancer(&format!("RED: {}\nRED: {}", LIGNES[0], LIGNES[1]));
        assert_eq!(code, Some(0), "{sortie}");
        let fil = fs::read_to_string(essai.dir.join("lydite").join("fil.jsonl")).unwrap();
        let rouge = fil.lines().find(|ligne| ligne.contains(r#""type":"main.rouge""#)).expect("un main.rouge");
        assert!(rouge.contains(CHACUN_SEUL), "{rouge}");
        // La liste des fichiers la porte une fois, avec son empreinte, comme les essais.
        assert_eq!(rouge.matches("donnee.txt ").count(), 1, "{rouge}");
        // La consigne le lui a dit, et n'ouvre `IMPOSSIBLE` qu'à une tâche qui ne peut pas se faire.
        let consigne = fs::read_to_string(essai.dir.join("consigne")).unwrap();
        for phrase in [
            "A file that several tests read goes on each of their lines.",
            "Write that line only when the task cannot be done, or when the request itself asks for it, never to say \
             that this case does not apply.",
        ] {
            assert!(consigne.contains(phrase), "{phrase} : {consigne}");
        }
    }

    #[test]
    fn un_essai_nomme_deux_fois_rougit_sa_tentative_et_le_message_dit_le_remede() {
        let essai = Essai::neuf("main-deux-fois");
        for (lignes, redit) in [
            ("RED: essai-1.txt\nRED: essai-2.txt essai-1.txt", ESSAIS[0]),
            ("RED: essai-1.txt donnee.txt\nRED: essai-1.txt", ESSAIS[0]),
            ("RED: essai-1.txt essai-2.txt donnee.txt\nRED: essai-2.txt donnee.txt", ESSAIS[1]),
            ("RED: essai-1.txt donnee.txt donnee.txt", DONNEE),
        ] {
            let (code, sortie) = essai.lancer(lignes);
            assert_eq!(code, Some(1), "{lignes} : {sortie}");
            let dite = format!(
                "the test file {redit} that the hand names (`RED: <file>`) is named twice: name a test on one line \
                 only, and a file that several tests read once on each of their lines\n"
            );
            assert!(sortie.contains(&dite), "{lignes} : {sortie}");
        }
    }
}
