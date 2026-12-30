//! La dernière marche d'une vague payée, jouée sur le binaire lui-même : l'ouverture de la PR que la forge rate une
//! fois, le corps d'une PR refusée, l'adresse d'une PR dont la note ne s'écrit pas, et un chemin du poste que le plan
//! cite, ou ne cite pas. Sans cargo, sans srt et sans réseau : le profil demande le mur sans l'exiger, le distant est
//! un dépôt nu à côté, `claude` et `gh` sont des faux. Sous Unix seulement : la fausse main est un script `sh` qui rend
//! à Lydite les réglages reçus. Les essais de `src/branchements/github/encore.rs` jouent les mêmes gestes partout.

#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// L'URL d'`origin` : `forge.test` ne se résout jamais, et `insteadOf` la renvoie au dépôt nu.
const URL: &str = "https://forge.test/p/d";

/// La fausse main : elle rend à Lydite les réglages qu'il lui passe, dit le mur inactif, et écrit `fait.txt`.
const FAUSSE_MAIN: &str = r#"#!/bin/sh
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
cat > /dev/null
echo fait > fait.txt
cat <<'FIN'
{"type":"system","subtype":"init","tools":["Bash","Edit"],"mcp_servers":[],"permissionMode":"acceptEdits"}
{"type":"result","subtype":"success","is_error":false,"result":"fait\nPREUVE: vert"}
FIN
"#;

/// Le faux `gh`, à côté de `depot` : il note ses appels ; son `n`-ième `pr create` rate et dit `echec-<n>` si ce
/// fichier est là, sinon il ouvre la PR 12 de la branche ; `pr view` la rend, sur la tête de la branche, ou dit qu'il
/// n'y en a pas. Si `sans-fil` est là, `pr view` met un dossier à la place du fil : la note d'après ne s'écrit pas.
const FAUX_GH: &str = r#"#!/bin/sh
d=$(dirname "$0")
echo "$*" >> "$d/appels"
case "$1 $2" in
  "pr create")
    cat > "$d/corps"
    n=$(grep -c '^pr create' "$d/appels")
    if [ -f "$d/echec-$n" ]; then cat "$d/echec-$n" >&2; exit 1; fi
    echo "$6" > "$d/branche" ;;
  "pr view")
    if [ ! -f "$d/branche" ]; then echo 'no pull requests found for branch "b"' >&2; exit 1; fi
    if [ -f "$d/sans-fil" ]; then mv "$d/lydite/fil.jsonl" "$d/fil.sauf"; mkdir "$d/lydite/fil.jsonl"; fi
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
        let dir = std::env::temp_dir().join(format!("lydite-encore-{nom}-{}", std::process::id()));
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

    /// `lydite launch libre --plan … --repo <depot> --pr main`, d'une tâche qui écrit `fait.txt` : son code, et stderr.
    fn lancer(&self, objectif: &str, depot: &str) -> (Option<i32>, String) {
        self.lancer_chez(&self.dir.join("leurre"), objectif, depot)
    }

    /// [`Essai::lancer`], de qui a `personnel` pour dossier personnel.
    fn lancer_chez(&self, personnel: &Path, objectif: &str, depot: &str) -> (Option<i32>, String) {
        let plan = format!(
            "plan 1\nobjectif : {objectif}\npreuve : exit 0\n\ntache a\nfichiers : fait.txt\n    Ecris fait.txt.\n"
        );
        self.ecrire("essai.plan", &plan);
        let mut commande = self.lydite();
        commande.args(["launch", "libre", "--plan", "essai.plan", "--pr", "main", "--repo", depot]);
        let sortie = commande.env("HOME", personnel).output().unwrap();
        (sortie.status.code(), String::from_utf8_lossy(&sortie.stderr).into_owned())
    }

    /// Les appels du faux `gh` qui touchent la PR, dans l'ordre, par leur second mot.
    fn appels(&self) -> Vec<String> {
        let texte = fs::read_to_string(self.dir.join("appels")).unwrap_or_default();
        let sur_la_pr = texte.lines().filter_map(|ligne| ligne.strip_prefix("pr "));
        sur_la_pr.map(|ligne| ligne.split(' ').next().unwrap().to_string()).collect()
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
fn une_pr_que_la_forge_rate_une_fois_s_ouvre_au_second_essai() {
    let essai = Essai::neuf("seconde");
    essai.ecrire("echec-1", "HTTP 502: Bad Gateway\n");
    let debut = std::time::Instant::now();
    let (code, erreur) = essai.lancer("un essai", "depot");
    assert_eq!(code, Some(0), "{erreur}");
    // Relue après la pause, puis ouverte, puis relue ; et le tour de la CI. Dix vraies secondes passent.
    assert_eq!(essai.appels(), ["create", "view", "view", "create", "view", "view"], "{erreur}");
    assert!(erreur.contains("next try in 10 s: ") && erreur.contains("HTTP 502: Bad Gateway"), "{erreur}");
    assert!(debut.elapsed().as_secs() >= 10, "{erreur}");
    essai.nettoyer();
}

#[test]
fn le_corps_d_une_pr_refusee_reste_et_le_refus_le_nomme() {
    let essai = Essai::neuf("corps");
    essai.ecrire("echec-1", "pull request create failed: GraphQL: Resource not accessible by personal access token\n");
    let (code, erreur) = essai.lancer("un essai", "depot");
    assert_eq!(code, Some(1), "{erreur}");
    // Un droit qui manque ne se rejoue pas.
    assert_eq!(essai.appels(), ["create", "view"], "{erreur}");
    let fichiers = fs::read_dir(essai.dir.join("lydite")).unwrap().map(|entree| entree.unwrap().path());
    let gardes: Vec<PathBuf> = fichiers.filter(|chemin| chemin.extension().is_some_and(|e| e == "corps")).collect();
    let [corps] = &gardes[..] else { panic!("un corps gardé : {gardes:?}\n{erreur}") };
    let garde = fs::read_to_string(corps).unwrap();
    assert!(garde.starts_with("Receipt\n"), "{garde}");
    assert_eq!(garde, fs::read_to_string(essai.dir.join("corps")).unwrap(), "celui que `gh` a reçu");
    assert!(erreur.contains("lydite : 8007 ") && erreur.contains(&corps.display().to_string()), "{erreur}");
    essai.nettoyer();
}

#[test]
fn l_adresse_de_la_pr_se_dit_meme_si_sa_note_ne_s_ecrit_pas() {
    let essai = Essai::neuf("adresse");
    essai.ecrire("sans-fil", "");
    let (code, erreur) = essai.lancer("un essai", "depot");
    assert_eq!(code, Some(1), "{erreur}");
    assert!(erreur.contains("the forge stops: a note of the forge cannot be written"), "{erreur}");
    assert!(erreur.contains("\nPR 12 · https://forge.test/p/d/pull/12\n"), "{erreur}");
    essai.nettoyer();
}

#[test]
fn un_chemin_du_poste_se_trouve_sans_sa_barre_et_partout_sauf_s_il_n_a_qu_un_nom() {
    let essai = Essai::neuf("chemins");
    let depot = essai.dir.join("depot").display().to_string();
    // `--repo` avec sa barre finale : le plan qui cite le dossier sans elle est refusé, avant toute main.
    let (code, erreur) = essai.lancer(&format!("lire {depot}"), &format!("{depot}/"));
    assert!(code == Some(2) && erreur.starts_with("lydite : 8005 "), "{code:?} {erreur}");
    assert!(erreur.contains(&format!("the workstation path {depot} appears in the objective")), "{erreur}");
    // Même pris entre deux noms, le dossier de quelqu'un compte.
    let (code, erreur) = essai.lancer(&format!("lire src{depot}s.txt"), &depot);
    assert!(code == Some(2) && erreur.starts_with("lydite : 8005 "), "{code:?} {erreur}");
    // Un dossier personnel d'un seul nom, qui ne nomme personne, s'y prend : la vague va jusqu'à sa PR.
    let (code, erreur) = essai.lancer_chez(Path::new("/app"), "lire src/app.rs", &depot);
    assert_eq!(code, Some(0), "{erreur}");
    essai.nettoyer();
}
