//! Ce que la PR dit de la relecture et ce que le relecteur sait, joué sur le binaire lui-même : une vague d'une tâche
//! critique dont le diff passe 1 Mo, et dont la main s'est d'abord dite impossible. Sans cargo, sans srt et sans
//! réseau : le profil demande le mur sans l'exiger, le distant est un dépôt nu à côté, `claude` et `gh` sont des faux.
//! Sous Unix seulement : la fausse main est un script `sh` qui rend à Lydite les réglages reçus. Les essais de
//! `src/conduite/relecture/tests/portee.rs` et de `src/conduite/publication/tests/portee.rs` jouent le reste partout.

#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};

/// L'URL d'`origin` : `forge.test` ne se résout jamais, et `insteadOf` la renvoie au dépôt nu.
const URL: &str = "https://forge.test/p/d";

/// La fausse main : elle rend à Lydite les réglages qu'il lui passe et dit le mur inactif. Relecteur, elle garde sa
/// consigne dans `relecteur` et la fin de son diff dans `diff`, et rend `remarques`, une fois. Main de la tâche, elle
/// écrit `fait.txt`, de plus de 1 Mo si `gros` est là, et finit à sa première tentative par une ligne `IMPOSSIBLE`.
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
repondre get_sandbox_dialog '{"enabled":false}'
cat > "$d/entree"
fin='PREUVE: vert'
if grep -q REMARQUES.lydite "$d/entree"; then
  cp "$d/entree" "$d/relecteur"
  tail -c 200 DIFF.lydite > "$d/diff"
  if [ -f "$d/remarques" ]; then mv "$d/remarques" REMARQUES.lydite; rm -f "$d/gros"; fi
else
  echo fait > fait.txt
  if [ -f "$d/gros" ]; then yes 'une ligne de travail' | head -c 1100000 > fait.txt; fi
  if [ ! -f "$d/premiere" ]; then : > "$d/premiere"; fin='IMPOSSIBLE: the disk looked full'; fi
fi
cat <<FIN
{"type":"system","subtype":"init","tools":["Bash","Edit"],"mcp_servers":[],"permissionMode":"acceptEdits"}
{"type":"result","subtype":"success","is_error":false,"result":"fait\\n$fin"}
FIN
"#;

/// Le faux `gh`, à côté de `depot` : il garde le corps de la PR 12 qu'il ouvre, la rend sur la tête de sa branche, et
/// dit sa CI verte.
const FAUX_GH: &str = r#"#!/bin/sh
d=$(dirname "$0")
case "$1 $2" in
  "pr create") cat > "$d/corps"; echo "$6" > "$d/branche" ;;
  "pr view")
    printf '{"number":12,"url":"https://forge.test/p/d/pull/12","state":"OPEN","mergeable":"MERGEABLE",'
    printf '"headRefOid":"%s"}\n' "$(git -C "$d/depot" rev-parse "$(cat "$d/branche")")" ;;
  "run list") echo '[{"status":"completed","conclusion":"success","name":"ci","workflowName":"ci"}]' ;;
  "api --hostname") echo '{"statuses":[]}' ;;
esac
"#;

/// Un dépôt, son distant nu, un dossier de Lydite où le profil `libre` est accepté, et les deux faux programmes.
struct Essai {
    dir: PathBuf,
}

impl Essai {
    fn neuf(nom: &str) -> Essai {
        let dir = std::env::temp_dir().join(format!("lydite-portee-{nom}-{}", std::process::id()));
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
        for (nom, texte) in [("claude", FAUSSE_MAIN), ("gh", FAUX_GH)] {
            essai.ecrire(nom, texte);
            fs::set_permissions(essai.dir.join(nom), fs::Permissions::from_mode(0o755)).unwrap();
        }
        essai.ecrire("remarques", "remarques 2\n\nrejoue\n    Green.\n\nnon rejoue\n    Windows.\n");
        essai.ecrire("lydite/profils/libre.profil", "sorte = claude\nmur = demande\n");
        let sortie = essai.lydite().args(["accept", "libre"]).output().unwrap();
        assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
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
            .env("LYDITE_GH", self.dir.join("gh"));
        commande
    }

    /// `lydite launch libre --plan … --pr main`, d'une tâche critique qui écrit `fait.txt`, jusqu'à une PR verte. Rend
    /// le corps de la PR, et la consigne du relecteur.
    fn lancer(&self) -> (String, String) {
        let plan = "plan 1\nobjectif : un essai\npreuve : exit 0\n\ntache a\nfichiers : fait.txt\ncritique : oui\n    \
                    Ecris fait.txt.\n";
        self.ecrire("essai.plan", plan);
        let mut commande = self.lydite();
        commande.args(["launch", "libre", "--plan", "essai.plan", "--pr", "main", "--repo", "depot"]);
        let sortie = commande.output().unwrap();
        assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
        let lire = |nom: &str| fs::read_to_string(self.dir.join(nom)).unwrap();
        (lire("corps"), lire("relecteur"))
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
fn la_pr_dit_la_coupe_du_diff_et_le_relecteur_sait_l_impossible_repris() {
    let essai = Essai::neuf("coupe");
    essai.ecrire("gros", "");
    let (corps, consigne) = essai.lancer();
    // Le relecteur a reçu un diff coupé, et la PR le dit.
    let diff = fs::read_to_string(essai.dir.join("diff")).unwrap();
    assert!(diff.contains("[diff coupé par Lydite : "), "{diff}");
    let portee = "\nReview scope: the changes in the files of 1 of 1 merged tasks (cut at 1 MB: the reviewer did not \
                  get the rest).\n";
    assert!(corps.contains(portee), "{corps}");
    // La main s'est d'abord dite impossible : la PR le dit sans sa raison, le relecteur avec elle.
    assert!(corps.contains("- Took back `IMPOSSIBLE`: a (") && !corps.contains("disk looked full"), "{corps}");
    assert!(consigne.contains("- task a\\n    | the disk looked full"), "{consigne}");
    // Ce que la PR publie des mots du relecteur lui est demandé en anglais.
    assert!(consigne.contains("Écris les lignes de `non rejoue` en anglais"), "{consigne}");
    assert!(corps.contains("\nNot replayed (from the review):\n- `Windows.`\n"), "{corps}");
    essai.nettoyer();
}

#[test]
fn un_diff_que_le_relecteur_a_recu_en_entier_ne_se_dit_pas_coupe() {
    let essai = Essai::neuf("entier");
    essai.ecrire("premiere", "");
    let (corps, consigne) = essai.lancer();
    assert!(corps.contains("\nReview scope: the changes in the files of 1 of 1 merged tasks.\n"), "{corps}");
    assert!(!corps.contains("Took back") && !consigne.contains("Took back"), "{consigne}");
    essai.nettoyer();
}

#[test]
fn la_coupe_est_celle_de_la_tete_jugee_pas_de_sa_correction() {
    let essai = Essai::neuf("jugee");
    essai.ecrire("gros", "");
    let bloquante = "remarque 1\nfichier : fait.txt\nbloquante : oui\n    Too big.\n\n";
    essai.ecrire("remarques", &format!("remarques 2\n\n{bloquante}rejoue\n    Green.\n\nnon rejoue\n    Windows.\n"));
    // La consigne gardée est celle du second relecteur, qui ne rend rien : lui aussi sait l'`IMPOSSIBLE` repris.
    let (corps, consigne) = essai.lancer();
    assert!(
        corps.contains("without a second review")
            && corps.contains("(cut at 1 MB: the reviewer did not get the rest)."),
        "{corps}"
    );
    assert!(consigne.contains("- task a\\n    | the disk looked full"), "{consigne}");
    essai.nettoyer();
}
