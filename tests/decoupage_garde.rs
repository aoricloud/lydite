//! Un plan découpé que la PR ne publierait pas (8005), joué sur le binaire lui-même : il va sur stdout, son refus sur
//! stderr, et `--dry-run` le montre en disant le refus à venir. Sans cargo, sans srt et sans réseau : le profil demande
//! le mur sans l'exiger, ou l'exige d'un faux srt pour une issue, le distant est un dépôt nu à côté, `claude` est un
//! faux et `gh` se dit connecté et rend une issue. Sous Unix seulement : la fausse main est un script `sh` qui rend à
//! Lydite les réglages reçus. Les essais de `src/conduite/decoupage/tests/garde.rs` jouent les mêmes refus partout.

#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};

/// L'URL d'`origin` : `forge.test` ne se résout jamais, et `insteadOf` la renvoie au dépôt nu.
const URL: &str = "https://forge.test/p/d";

/// La fausse main : elle rend à Lydite les réglages qu'il lui passe, dit le mur inactif, et copie `plan` en
/// `PLAN.lydite` : elle n'est jamais que le découpeur. Elle laisse la trace `lancee` et sa `consigne`. Le mur que ses
/// réglages demandent est dit actif sous le profil `mure`, qui l'exige.
const FAUSSE_MAIN: &str = r#"#!/bin/sh
d=$(dirname "$0")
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
sources='[{"source":"flagSettings"}]'
repondre get_settings '{"applied":{"model":"'$modele'"},"effective":'"$reglages"',"sources":'$sources'}'
repondre list_permission_rules '{"state":{"rules":['"$(regles allow),$(regles deny)"']}}'
repondre get_hooks_listing '{"policy":{"allDisabled":true}}'
actif=false
case $reglages in *'"failIfUnavailable":true'*) actif=true ;; esac
repondre get_sandbox_dialog '{"supported":true,"enabled":'$actif',"enabled_in_settings":'$actif',"mode":"regular"}'
cat > "$d/consigne"
echo x >> "$d/lancee"
cp "$d/plan" PLAN.lydite
cat <<'FIN'
{"type":"system","subtype":"init","tools":["Bash","Edit"],"mcp_servers":[],"permissionMode":"acceptEdits"}
{"type":"result","subtype":"success","is_error":false,"result":"fait\nPREUVE: vert"}
FIN
"#;

/// Le faux `gh` : il rend l'issue 7, et se dit connecté.
const FAUX_GH: &str = r#"#!/bin/sh
if [ "$1" = issue ]; then
  echo '{"number":7,"state":"OPEN","title":"t","body":"c","url":"https://forge.test/p/d/issues/7"}'
fi
"#;

/// Le faux srt : il saute `--settings <fichier>`, puis joue la preuve.
const FAUX_SRT: &str = "#!/bin/sh\nshift 2\nexec \"$@\"\n";

/// Un dépôt, son distant nu, un dossier de Lydite où les profils `libre` et `mure` sont acceptés, et les faux
/// programmes.
struct Essai {
    dir: PathBuf,
}

impl Essai {
    fn neuf(nom: &str) -> Essai {
        let dir = std::env::temp_dir().join(format!("lydite-garde-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("depot")).unwrap();
        fs::create_dir_all(dir.join("lydite").join("profils")).unwrap();
        let essai = Essai { dir };
        essai.git(&["init", "-q", "-b", "main"]);
        essai.git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "base"]);
        let nu = essai.dir.join("distant.git").display().to_string();
        essai.git(&["init", "-q", "--bare", &nu]);
        essai.git(&["remote", "add", "origin", URL]);
        essai.git(&["config", &format!("url.{nu}.insteadOf"), URL]);
        essai.git(&["push", "-q", "origin", "HEAD:refs/heads/main"]);
        for (nom, texte) in [("claude", FAUSSE_MAIN), ("gh", FAUX_GH), ("srt", FAUX_SRT)] {
            essai.ecrire(nom, texte);
            fs::set_permissions(essai.dir.join(nom), fs::Permissions::from_mode(0o755)).unwrap();
        }
        for (nom, mur) in [("libre", "demande"), ("mure", "exige")] {
            essai.ecrire(&format!("lydite/profils/{nom}.profil"), &format!("sorte = claude\nmur = {mur}\n"));
            let sortie = essai.lydite().args(["accept", nom]).output().unwrap();
            assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
        }
        essai
    }

    fn ecrire(&self, nom: &str, texte: &str) {
        fs::write(self.dir.join(nom), texte).unwrap();
    }

    fn git(&self, args: &[&str]) {
        let mut commande = Command::new("git");
        let sortie = self.a_part(&mut commande).current_dir(self.dir.join("depot")).args(args).output().unwrap();
        assert!(sortie.status.success(), "git {args:?} : {}", dit(&sortie));
    }

    /// La commande sans ce que l'environnement de qui lance l'essai lui ferait lire : un dossier personnel de leurre,
    /// jamais créé, et aucune variable de Lydite, de cargo ou d'un dépôt de git.
    fn a_part<'c>(&self, commande: &'c mut Command) -> &'c mut Command {
        for (nom, _) in std::env::vars_os() {
            let lu = nom.to_string_lossy().to_uppercase();
            if ["LYDITE_", "CARGO_", "GIT_", "XDG_", "GH_"].iter().any(|debut| lu.starts_with(debut)) {
                commande.env_remove(&nom);
            }
        }
        let leurre = self.dir.join("leurre");
        commande.env("HOME", &leurre).env("USERPROFILE", &leurre).env("CLAUDE_CONFIG_DIR", leurre.join("claude"))
    }

    fn lydite(&self) -> Command {
        let mut commande = Command::new(env!("CARGO_BIN_EXE_lydite"));
        self.a_part(&mut commande)
            .current_dir(&self.dir)
            .env("LYDITE_DOSSIER", self.dir.join("lydite"))
            .env("LYDITE_CLAUDE", self.dir.join("claude"))
            .env("LYDITE_SRT", self.dir.join("srt"))
            .env("LYDITE_GH", self.dir.join("gh"));
        commande
    }

    /// Le plan que le découpeur écrit, d'une tâche à ces `fichiers`, sous cet objectif et cette preuve.
    fn poser(&self, objectif: &str, preuve: &str, fichiers: &str) -> String {
        let plan = format!(
            "plan 1\nobjectif : {objectif}\npreuve : {preuve}\n\ntache a\nfichiers : {fichiers}\nmodele : haiku\n    \
             Ecris-les.\n"
        );
        self.ecrire("plan", &plan);
        plan
    }

    /// `lydite launch libre "un essai" --split --verify <preuve> --repo depot --pr main`, et `plus` : son code, stdout
    /// et stderr.
    fn decouper(&self, preuve: &str, plus: &[&str]) -> (Option<i32>, String, String) {
        self.lancer(&["libre", "un essai", "--verify", preuve], plus)
    }

    fn lancer(&self, quoi: &[&str], plus: &[&str]) -> (Option<i32>, String, String) {
        self.lancer_sans_pr(quoi, &[&["--pr", "main"], plus].concat())
    }

    fn lancer_sans_pr(&self, quoi: &[&str], plus: &[&str]) -> (Option<i32>, String, String) {
        let mut commande = self.lydite();
        commande.arg("launch").args(quoi).args(["--split", "--repo", "depot"]).args(plus);
        let sortie = commande.output().unwrap();
        let (dit, erreur) = (String::from_utf8_lossy(&sortie.stdout), String::from_utf8_lossy(&sortie.stderr));
        (sortie.status.code(), dit.into_owned(), erreur.into_owned())
    }

    /// La consigne du découpeur lui dit de ne rien mettre sous `.github/`.
    fn regle_dite(&self) -> bool {
        let regle = "aucun chemin de `fichiers` n'est sous `.github/`";
        fs::read_to_string(self.dir.join("consigne")).unwrap().contains(regle)
    }

    /// Le nombre de mains parties.
    fn lancees(&self) -> usize {
        fs::read_to_string(self.dir.join("lancee")).unwrap_or_default().lines().count()
    }

    fn nettoyer(self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn dit(sortie: &Output) -> String {
    let (dit, erreur) = (String::from_utf8_lossy(&sortie.stdout), String::from_utf8_lossy(&sortie.stderr));
    format!("code {:?}\nstdout : {dit}\nstderr : {erreur}", sortie.status.code())
}

#[test]
fn un_plan_decoupe_que_la_pr_ne_publierait_pas_va_sur_stdout_et_son_refus_sur_stderr() {
    let essai = Essai::neuf("perdu");
    let plan = essai.poser("un essai", "exit 0", ".github/ci.yml");
    let (code, dit, erreur) = essai.decouper("exit 0", &[]);
    assert_eq!((code, dit), (Some(2), plan), "{erreur}");
    let suite = "\nthe plan is on stdout: correct it, then launch it with --plan\nlydite : 8005 ";
    assert!(erreur.contains(suite) && erreur.contains("task a list .github/ci.yml"), "{erreur}");
    // Sans `--dry-run`, il se juge en plan découpé : sa PR ne citerait pas la première ligne des tâches.
    assert!(erreur.contains("so that the splitter keeps clear of `.github/`"), "{erreur}");
    assert_eq!((essai.lancees(), essai.regle_dite()), (1, true), "le découpeur seul est parti, et savait la règle");
    // De même d'un fichier que Lydite protège de toute main, avec le refus que `--plan` en ferait.
    let plan = essai.poser("un essai", "exit 0", "fait.txt docs/AGENTS.md");
    let (code, dit, erreur) = essai.decouper("exit 0", &[]);
    assert_eq!((code, dit), (Some(2), plan), "{erreur}");
    let suite = "\nthe plan is on stdout: correct it, then launch it with --plan\nlydite : 6024 ";
    assert!(erreur.contains(suite) && erreur.contains("Take it out of the plan"), "{erreur}");
    essai.nettoyer();
}

#[test]
fn sans_pr_un_plan_qui_nomme_un_fichier_protege_va_aussi_sur_stdout_et_son_refus_sur_stderr() {
    let essai = Essai::neuf("sans-pr");
    let quoi = ["libre", "un essai", "--verify", "exit 0"];
    let plan = essai.poser("un essai", "exit 0", "fait.txt docs/AGENTS.md");
    let (code, dit, erreur) = essai.lancer_sans_pr(&quoi, &[]);
    assert_eq!((code, dit), (Some(2), plan.clone()), "{erreur}");
    let suite = "\nthe plan is on stdout: correct it, then launch it with --plan\nlydite : 6024 ";
    assert!(erreur.contains(suite) && erreur.contains("Take it out of the plan"), "{erreur}");
    assert_eq!(essai.lancees(), 1, "le découpeur seul est parti");
    // `--dry-run` montre le plan, et dit le refus à venir.
    let (code, dit, erreur) = essai.lancer_sans_pr(&quoi, &["--dry-run"]);
    assert_eq!((code, dit), (Some(0), plan), "{erreur}");
    assert!(erreur.contains("\nLydite would refuse this plan:\nlydite : 6024 "), "{erreur}");
    assert_eq!(essai.lancees(), 2, "un second découpeur, et aucune autre main");
    essai.nettoyer();
}

#[test]
fn un_plan_aux_deux_refus_dit_celui_du_fichier_protege_et_pas_celui_de_la_pr() {
    let essai = Essai::neuf("deux-refus");
    let plan = essai.poser("un essai", "exit 0", ".github/ci.yml docs/AGENTS.md");
    for (plus, attendu, suite) in [
        (&[] as &[&str], 2, "\nthe plan is on stdout: correct it, then launch it with --plan\nlydite : 6024 "),
        (&["--dry-run"], 0, "\nLydite would refuse this plan:\nlydite : 6024 "),
    ] {
        let (code, dit, erreur) = essai.decouper("exit 0", plus);
        assert_eq!((code, dit), (Some(attendu), plan.clone()), "{erreur}");
        assert!(erreur.contains(suite) && !erreur.contains("8005"), "{erreur}");
    }
    essai.nettoyer();
}

#[test]
fn le_plan_refuse_d_une_issue_rappelle_le_mur_et_la_relecture_que_plan_n_exige_pas() {
    let essai = Essai::neuf("issue");
    let plan = essai.poser("Issue #7", "exit 0", ".github/ci.yml");
    let (code, dit, erreur) = essai.lancer(&["mure", "--issue", "7", "--verify", "exit 0"], &[]);
    assert_eq!((code, dit), (Some(2), plan), "{erreur}");
    let suite = "correct it, then launch it with --plan, under a Claude Code profile that requires the wall, with \
                 `critique : oui` in each of its tasks\nlydite : 8005 ";
    assert!(erreur.contains(suite) && essai.regle_dite(), "{erreur}");
    essai.nettoyer();
}

#[test]
fn dry_run_sur_une_issue_rappelle_le_mur_et_la_relecture_que_plan_n_exige_pas() {
    let essai = Essai::neuf("issue-montree");
    // Un plan que la PR refuserait, un que Lydite refuserait avec ou sans elle, puis un qui partirait : le plan montré
    // ne porte `critique` dans aucun. Après un refus, il se corrige avant de se lancer.
    for (fichiers, refus, geste) in [
        (".github/ci.yml", Some("lydite : 8005 "), "correct it, then launch it with --plan"),
        ("docs/AGENTS.md", Some("lydite : 6024 "), "correct it, then launch it with --plan"),
        ("fait.txt", None, "launch this plan with --plan"),
    ] {
        let plan = essai.poser("Issue #7", "exit 0", fichiers);
        let (code, dit, erreur) = essai.lancer(&["mure", "--issue", "7", "--verify", "exit 0"], &["--dry-run"]);
        assert_eq!((code, dit), (Some(0), plan), "{erreur}");
        let rappel = format!(
            "\n{geste}, under a Claude Code profile that requires the wall, with `critique : oui` in each of its \
             tasks\n"
        );
        assert!(erreur.ends_with(&rappel), "{erreur}");
        assert_eq!(erreur.matches("--plan").count(), 1, "{erreur}");
        assert!(refus.map_or(!erreur.contains("lydite : "), |refus| erreur.contains(refus)), "{erreur}");
    }
    essai.nettoyer();
}

#[test]
fn un_plan_ecrit_en_crlf_se_montre_sans_ses_retours_chariot() {
    let essai = Essai::neuf("crlf");
    let plan = essai.poser("un essai", "exit 0", ".github/ci.yml");
    essai.ecrire("plan", &plan.replace('\n', "\r\n"));
    for plus in [&[] as &[&str], &["--dry-run"]] {
        let (_, dit, erreur) = essai.decouper("exit 0", plus);
        assert_eq!(dit, plan, "{erreur}");
        assert!(erreur.contains("lydite : 8005 "), "{erreur}");
    }
    essai.nettoyer();
}

#[test]
fn dry_run_avec_pr_montre_le_plan_et_dit_le_refus_a_venir() {
    let essai = Essai::neuf("montre");
    // Une tâche sous `.github/`, puis une preuve qui cite un chemin du poste : le plan, et le refus qu'il aurait.
    let poste = essai.dir.join("depot").display().to_string();
    let preuve = format!("test -d {poste}");
    for (preuve, fichiers, vu) in [
        ("exit 0", ".github/ci.yml", "task a list .github/ci.yml".to_string()),
        (preuve.as_str(), "fait.txt", format!("the workstation path {poste} appears in the proof")),
    ] {
        let plan = essai.poser("un essai", preuve, fichiers);
        let (code, dit, erreur) = essai.decouper(preuve, &["--dry-run"]);
        assert_eq!((code, dit), (Some(0), plan), "{erreur}");
        let suite = "\nwith --pr, Lydite would refuse this plan:\nlydite : 8005 ";
        assert!(erreur.contains(suite) && erreur.contains(&vu), "{erreur}");
    }
    // Un fichier que Lydite protège de toute main : le refus ne tient pas à `--pr`, et stderr ne le dit pas.
    let plan = essai.poser("un essai", "exit 0", "fait.txt docs/AGENTS.md");
    let (code, dit, erreur) = essai.decouper("exit 0", &["--dry-run"]);
    assert_eq!((code, dit), (Some(0), plan), "{erreur}");
    assert!(erreur.contains("\nLydite would refuse this plan:\nlydite : 6024 "), "{erreur}");
    // Un plan que la PR publierait : rien de plus sur stderr.
    let plan = essai.poser("un essai", "exit 0", "fait.txt");
    let (code, dit, erreur) = essai.decouper("exit 0", &["--dry-run"]);
    assert_eq!((code, dit), (Some(0), plan), "{erreur}");
    assert!(!erreur.contains("8005") && !erreur.contains("--plan"), "{erreur}");
    essai.nettoyer();
}

#[test]
fn dry_run_dit_le_refus_que_plan_aurait_pour_une_premiere_ligne() {
    let essai = Essai::neuf("premiere");
    let poste = essai.dir.join("depot").display().to_string();
    let plan = essai.poser("un essai", "exit 0", "fait.txt").replace("Ecris-les.", &format!("Dans {poste}, ecris."));
    essai.ecrire("plan", &plan);
    let (code, dit, erreur) = essai.decouper("exit 0", &["--dry-run"]);
    assert_eq!((code, dit), (Some(0), plan), "{erreur}");
    let vu = format!("the workstation path {poste} appears in the first line of the objective of task 1");
    assert!(erreur.contains(&vu) && erreur.contains("Change that text of the plan"), "{erreur}");
    essai.nettoyer();
}

#[cfg(target_os = "linux")]
#[test]
fn un_stdout_plein_ne_perd_pas_le_refus() {
    let essai = Essai::neuf("plein");
    essai.poser("un essai", "exit 0", ".github/ci.yml");
    let mut commande = essai.lydite();
    commande.args(["launch", "libre", "un essai", "--verify", "exit 0", "--split", "--repo", "depot", "--pr", "main"]);
    let plein = fs::OpenOptions::new().write(true).open("/dev/full").unwrap();
    let sortie = commande.stdout(plein).output().unwrap();
    let erreur = String::from_utf8_lossy(&sortie.stderr);
    assert_eq!(sortie.status.code(), Some(2), "{erreur}");
    assert!(erreur.contains("lydite : 6006 ") && erreur.contains("lydite : 8005 "), "{erreur}");
    essai.nettoyer();
}
