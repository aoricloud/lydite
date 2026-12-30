//! Une clé que l'API refuse, jouée sur le binaire lui-même : au premier refus (HTTP 401), aucune main ne repart ni ne
//! part, et Lydite dit la clé, par le nom de sa variable, et quoi faire. Sous Unix seulement : la fausse main est un
//! script `sh`, qui rend à Lydite les réglages qu'il lui passe. Sans cargo, sans vrai `claude` ni vrai `gh`, sans mur
//! et sans réseau : le distant est un dépôt nu à côté.

#![cfg(unix)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// L'URL d'`origin` : `forge.test` ne se résout jamais, et `insteadOf` la renvoie au dépôt nu.
const URL: &str = "https://forge.test/p/d";

/// La variable que la clé `cle` du profil nomme, et sa valeur : un leurre que rien de Lydite n'écrit.
const VARIABLE: &str = "ESSAI_CLE";
const LEURRE: &str = "leurre-de-la-cle-WXYZ";

/// Un profil chez un fournisseur, et un autre sous la connexion de Claude Code.
const FOURNISSEUR: &str = "sorte = claude\nmur = demande\napi = https://api.exemple.test\ncle = ESSAI_CLE\n";
const CONNEXION: &str = "sorte = claude\nmur = demande\n";

/// La fausse main : elle ajoute une ligne à `appels` (l'objectif de sa tâche, ou `relecteur`), puis fait ce que dit son
/// objectif :
///
/// - « refusee » : l'API refuse sa clé. La ligne `result` est celle de Claude Code 2.1.332 devant un 401, réduite aux
///   champs que Lydite lit ; son texte est celui d'un fournisseur qui redit la fin de la clé ;
/// - « interdite » : la même, en 403 ;
/// - « tardive » : elle attend que le fil dise un refus de clé, puis finit en erreur, sans statut ;
/// - « coupee » : la même, sur une surcharge de l'API (529) si le fil a dit ce refus ;
/// - « relecteur » : une relecture sans remarque, ou, si une tâche qu'il relit dit « revoquee », le même 401, ou, si
///   elle dit « remarquee », une remarque bloquante, dont la correction finit sur ce 401 ;
/// - sinon, elle écrit `<bac>.txt` et finit verte.
///
/// D'abord, une « -apres-arret » attend que le fil dise qu'un arrêt a retenu une tâche (7024), et une « -libre » le
/// fichier `libre` de l'essai.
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
entree=$(cat)
echo '{"type":"system","subtype":"init","tools":["Bash"],"mcp_servers":[],"permissionMode":"acceptEdits"}'
finir() {
  printf '{"type":"result","subtype":"success","is_error":%s,%s"num_turns":1,"result":"%s"}\n' "$1" "$2" "$3"
  exit 0
}
prete() {
  case $entree in
  *-apres-arret*) grep -q '"code":7024' "$ici/lydite/fil.jsonl" ;;
  *-libre*) test -e "$ici/libre" ;;
  esac
}
for _ in $(seq 600); do prete && break; sleep 0.1; done
api='Failed to authenticate. API Error:'
case $entree in
*REMARQUES.lydite*)
  echo relecteur >> "$ici/appels"
  case $entree in
  *revoquee*) finir true '"api_error_status":401,' "$api 401" ;;
  *remarquee*)
    fichier=$(sed -n 's/^+++ b\///p' DIFF.lydite | head -1)
    printf 'remarques 2\n\nremarque 1\nfichier : %s\nbloquante : oui\n    Non.\n' "$fichier" > REMARQUES.lydite
    printf '\nrejoue\n    Vert.\n\nnon rejoue\n    Rien.\n' >> REMARQUES.lydite
    finir false '' 'PREUVE: vert' ;;
  esac
  printf 'remarques 2\n\nrejoue\n    Vert.\n\nnon rejoue\n    Rien.\n' > REMARQUES.lydite
  finir false '' 'PREUVE: vert' ;;
*"Corrige au plus petit"*)
  echo correction >> "$ici/appels"
  finir true '"api_error_status":401,' "$api 401" ;;
*refusee*)
  echo refusee >> "$ici/appels"
  finir true '"api_error_status":401,' "$api 401 Authentication Fails, Your api key: ****WXYZ is invalid" ;;
*interdite*)
  echo interdite >> "$ici/appels"
  finir true '"api_error_status":403,' "$api 403 Forbidden" ;;
*tardive* | *coupee*)
  case $entree in *coupee*) nom=coupee statut='"api_error_status":529,' ;; *) nom=tardive statut= ;; esac
  echo $nom >> "$ici/appels"
  for _ in $(seq 300); do grep -q '"code":7025' "$ici/lydite/fil.jsonl" && break; sleep 0.1; done
  grep -q '"code":7025' "$ici/lydite/fil.jsonl" || statut=
  finir true "$statut" 'boum' ;;
*)
  echo bonne >> "$ici/appels"
  echo fait > "$(basename "$PWD").txt"
  finir false '' 'PREUVE: vert' ;;
esac
"#;

/// Un dépôt, son distant nu, la fausse main, un faux `gh` qui se dit connecté, et un dossier de Lydite dont le profil
/// `essai` est accepté.
struct Essai {
    dir: PathBuf,
}

impl Essai {
    fn neuf(nom: &str, profil: &str) -> Essai {
        let dir = std::env::temp_dir().join(format!("lydite-cle-{nom}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("depot")).unwrap();
        fs::create_dir_all(dir.join("lydite").join("profils")).unwrap();
        let essai = Essai { dir };
        let nu = essai.dir.join("distant.git").display().to_string();
        essai.git(&["init", "-q", "-b", "main"]);
        essai.git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "base"]);
        essai.git(&["init", "-q", "--bare", &nu]);
        essai.git(&["remote", "add", "origin", URL]);
        essai.git(&["config", &format!("url.{nu}.insteadOf"), URL]);
        essai.git(&["push", "-q", "origin", "main"]);
        essai.programme("claude", FAUSSE_MAIN);
        essai.programme("gh", "#!/bin/sh\nexit 0\n");
        fs::write(essai.dir.join("lydite").join("profils").join("essai.profil"), profil).unwrap();
        let sortie = essai.lydite().args(["accept", "essai"]).output().unwrap();
        assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
        essai
    }

    /// Pose un programme. `install` en écrit une copie : un autre essai qui lance un processus au même instant n'en
    /// tient pas le descripteur d'écriture, et son `exec` ne rend pas « Text file busy ».
    fn programme(&self, nom: &str, texte: &str) {
        let source = self.dir.join(format!("{nom}.source"));
        fs::write(&source, texte).unwrap();
        let pose = Command::new("install").args(["-m", "755"]).arg(source).arg(self.dir.join(nom)).status();
        assert!(pose.unwrap().success(), "{nom}");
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
            if ["LYDITE_", "CARGO_", "GIT_", "XDG_", "GH_", "ANTHROPIC_"].iter().any(|debut| lu.starts_with(debut)) {
                commande.env_remove(&nom);
            }
        }
        let leurre = self.dir.join("leurre");
        commande
            .current_dir(self.dir.join("depot"))
            .env("HOME", &leurre)
            .env("CLAUDE_CONFIG_DIR", leurre.join("claude"))
    }

    fn lydite(&self) -> Command {
        let mut commande = Command::new(env!("CARGO_BIN_EXE_lydite"));
        self.a_part(&mut commande)
            .env("LYDITE_DOSSIER", self.dir.join("lydite"))
            .env("LYDITE_CLAUDE", self.dir.join("claude"))
            .env("LYDITE_GH", self.dir.join("gh"))
            .env(VARIABLE, LEURRE);
        commande
    }

    /// `lydite launch essai --plan <plan>`, et `plus`, sur ces tâches : l'id de chacune est aussi son objectif, `!`
    /// après lui la rend critique, et `<id>` après un `<` dit celle dont elle dépend. Rend le code et stderr ; rien n'y
    /// dit la clé, ni au fil.
    fn lancer(&self, taches: &[&str], plus: &[&str]) -> (Option<i32>, String) {
        self.finir(self.demarrer(taches, plus))
    }

    fn demarrer(&self, taches: &[&str], plus: &[&str]) -> Child {
        let taches: String = taches
            .iter()
            .map(|tache| match (tache.strip_suffix('!'), tache.split_once('<')) {
                (Some(id), _) => format!("\ntache {id}\ncritique : oui\n    Fais {id}.\n"),
                (_, Some((id, avant))) => format!("\ntache {id}\ndepend : {avant}\n    Fais {id}.\n"),
                _ => format!("\ntache {tache}\n    Fais {tache}.\n"),
            })
            .collect();
        let plan = self.dir.join("essai.plan");
        fs::write(&plan, format!("plan 1\nobjectif : un essai\npreuve : git status\n{taches}")).unwrap();
        let mut lancement = self.lydite();
        lancement.args(["launch", "essai", "--plan"]).arg(&plan).args(plus);
        lancement.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap()
    }

    fn finir(&self, lancement: Child) -> (Option<i32>, String) {
        let sortie = lancement.wait_with_output().unwrap();
        let fil = self.fil();
        assert!(!fil.contains(LEURRE) && !dit(&sortie).contains(LEURRE), "la clé ne s'écrit nulle part");
        (sortie.status.code(), String::from_utf8_lossy(&sortie.stderr).into_owned())
    }

    fn fil(&self) -> String {
        lire(&self.dir.join("lydite").join("fil.jsonl"))
    }

    /// Les mains lancées, dans l'ordre de leurs noms.
    fn appels(&self) -> Vec<String> {
        let mut appels: Vec<String> = lire(&self.dir.join("appels")).lines().map(String::from).collect();
        appels.sort();
        appels
    }

    /// Le bloc de stderr qui dit l'issue de la tâche `id`.
    fn issue(&self, erreur: &str, id: &str) -> String {
        let debut = erreur.lines().position(|ligne| ligne.ends_with(&format!("({id})")));
        let lignes = erreur.lines().skip(debut.unwrap_or_else(|| panic!("{id} : {erreur}")));
        lignes.take(4).collect::<Vec<_>>().join("\n")
    }
}

impl Drop for Essai {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn lire(chemin: &Path) -> String {
    fs::read_to_string(chemin).unwrap_or_default()
}

fn dit(sortie: &Output) -> String {
    let (dit, erreur) = (String::from_utf8_lossy(&sortie.stdout), String::from_utf8_lossy(&sortie.stderr));
    format!("code {:?}\nstdout : {dit}\nstderr : {erreur}", sortie.status.code())
}

#[test]
fn une_cle_refusee_arrete_les_departs_et_dit_sa_variable() {
    let essai = Essai::neuf("departs", FOURNISSEUR);
    // Quatre mains à la fois : elles partent toutes avant la première réponse. Les deux autres ne partent pas.
    let taches = ["refusee1", "refusee2", "refusee3", "refusee4", "refusee5", "refusee6"];
    let (code, erreur) = essai.lancer(&taches, &["--pr", "main"]);
    assert_eq!(code, Some(1), "{erreur}");
    assert_eq!(essai.appels(), ["refusee"; 4], "ni relance ni autre départ : {erreur}");
    // Une tâche qui ne part pas n'a pas de bac.
    let branches = essai.git(&["branch", "--list", "lydite/main-*"]);
    assert_eq!(branches.lines().count(), 4, "{branches}");
    for tache in taches {
        let issue = essai.issue(&erreur, tache);
        assert!(issue.starts_with("refused: ") && issue.contains("refused (7025): "), "{tache} : {issue}");
        assert!(issue.contains(VARIABLE) && issue.contains("HTTP 401"), "{tache} : {issue}");
        // Le fournisseur redit la fin de la clé : son texte n'entre pas dans le refus.
        assert!(!issue.contains("WXYZ"), "{tache} : {issue}");
    }
    // La forge finit sur la même cause, non sur « réessaie » : rien n'est poussé.
    // Le code entier : les ids des mains, que ce texte porte, sont des chiffres.
    assert!(erreur.contains("lydite : 7025 vague.cle_refusee") && !erreur.contains("lydite : 8004 "), "{erreur}");
    assert_eq!(essai.git(&["ls-remote", "--heads", "origin", "lydite/*"]), "");
}

#[test]
fn sans_fournisseur_c_est_la_connexion_de_claude_code_qui_est_dite() {
    let essai = Essai::neuf("connexion", CONNEXION);
    let (code, erreur) = essai.lancer(&["refusee", "bonne<refusee"], &[]);
    assert_eq!((code, essai.appels()), (Some(1), vec!["refusee".to_string()]), "{erreur}");
    // Celle qui dépend de la première aussi : c'est la clé qui se dit, non une dépendance qui manque (7011).
    for tache in ["refusee", "bonne"] {
        let issue = essai.issue(&erreur, tache);
        assert!(issue.contains("refused (7025): ") && issue.contains("claude auth login"), "{issue}");
        assert!(!issue.contains(VARIABLE), "le profil ne nomme pas de variable : {issue}");
    }
}

#[test]
fn un_403_n_est_pas_une_cle_refusee() {
    // Un relais, une région ou un droit qui manque rendent aussi 403 : la tâche garde sa relance.
    let essai = Essai::neuf("403", FOURNISSEUR);
    let (code, erreur) = essai.lancer(&["interdite"], &[]);
    assert_eq!((code, essai.appels()), (Some(1), vec!["interdite".to_string(); 2]), "{erreur}");
    assert!(!erreur.contains("(7025)"), "{erreur}");
}

#[test]
fn une_main_partie_avant_le_refus_finit_mais_ne_repart_pas() {
    let essai = Essai::neuf("tardive", FOURNISSEUR);
    let (code, erreur) = essai.lancer(&["refusee", "tardive", "coupee", "bonne"], &["--pr", "main"]);
    let appels = ["bonne", "coupee", "refusee", "tardive"].map(String::from).to_vec();
    assert_eq!((code, essai.appels()), (Some(1), appels), "{erreur}");
    // Ni relance après une erreur, ni reprise après une coupure de l'API.
    for tache in ["tardive", "coupee"] {
        let issue = essai.issue(&erreur, tache);
        assert!(issue.contains("refused (7025): ") && issue.contains(VARIABLE), "{issue}");
    }
    assert!(erreur.contains("(bonne)") && erreur.contains("assembled: "), "ce qui est fait reste pris : {erreur}");
    // Et ce qui est assemblé se pousse.
    let poussee = essai.git(&["ls-remote", "--heads", "origin", "lydite/*"]);
    assert!(poussee.contains("refs/heads/lydite/vague-"), "{poussee} : {erreur}");
}

#[test]
fn le_relecteur_ne_part_que_s_il_a_une_autre_cle() {
    // La même clé, ou la même connexion : il ne part pas, le travail critique n'est pas relu, et le refus 7016 dit
    // pourquoi.
    for (nom, profil, dite) in [("relecteur", FOURNISSEUR, VARIABLE), ("meme-connexion", CONNEXION, "Claude Code uses")]
    {
        let essai = Essai::neuf(nom, profil);
        let (code, erreur) = essai.lancer(&["bonne!", "refusee"], &["--pr", "main"]);
        assert_eq!((code, essai.appels()), (Some(1), ["bonne", "refusee"].map(String::from).to_vec()), "{erreur}");
        let refus = erreur.split("lydite : 7016 ").nth(1).unwrap_or_else(|| panic!("{erreur}"));
        assert!(refus.contains("does not start, 7025 vague.cle_refusee: ") && refus.contains(dite), "{refus}");
        // Rien n'est poussé : c'est la vague entière qui repart, non ses seules tâches à refaire.
        assert_eq!(essai.git(&["ls-remote", "--heads", "origin", "lydite/*"]), "", "{erreur}");
        assert!(!refus.contains("the tasks that are not assembled"), "{refus}");
        // Le conseil de la vague première le sait : une tâche critique assemblée n'a pas été relue.
        let issue = essai.issue(&erreur, "refusee");
        assert!(issue.contains("look yourself at each critical one that was not reviewed"), "{issue}");
    }
    // Chez Anthropic, sous la connexion de Claude Code : il relit ce qui est assemblé.
    let essai = Essai::neuf("ailleurs", &format!("{FOURNISSEUR}api_relecteur = anthropic\n"));
    let (code, erreur) = essai.lancer(&["bonne!", "refusee"], &[]);
    let appels = ["bonne", "refusee", "relecteur"].map(String::from).to_vec();
    assert_eq!((code, essai.appels()), (Some(1), appels), "{erreur}");
    assert!(erreur.contains("review taken"), "{erreur}");
    // Refusée à son tour, c'est cette connexion que le refus dit, non la variable du fournisseur ; une seule fois.
    let essai = Essai::neuf("revoquee", &format!("{FOURNISSEUR}api_relecteur = anthropic\n"));
    let (code, erreur) = essai.lancer(&["revoquee!"], &[]);
    assert_eq!((code, essai.appels()), (Some(1), ["bonne", "relecteur"].map(String::from).to_vec()), "{erreur}");
    let refus = erreur.split("lydite : 7016 ").nth(1).unwrap_or_else(|| panic!("{erreur}"));
    assert!(refus.contains("claude auth login") && !refus.contains(VARIABLE), "{refus}");
    // Ce travail n'est pas relu : le conseil n'est pas de le prendre.
    assert!(erreur.contains(PAS_TEL_QUEL) && !erreur.contains(PRENDRE), "{erreur}");
}

/// Ce que le refus d'une main qui relit ou corrige dit du travail déjà fait, et ce que dit celui d'une main de tâche.
const PAS_TEL_QUEL: &str = "do not take that work as it is";
const PRENDRE: &str = "bring them into your base";

#[test]
fn une_cle_refusee_a_la_correction_ne_conseille_pas_de_prendre_un_travail_a_remarques() {
    let essai = Essai::neuf("correction", CONNEXION);
    let (code, erreur) = essai.lancer(&["remarquee!"], &["--pr", "main"]);
    let appels = ["bonne", "correction", "relecteur"].map(String::from).to_vec();
    assert_eq!((code, essai.appels()), (Some(1), appels), "{erreur}");
    let refus = erreur.split("lydite : 7017 ").nth(1).unwrap_or_else(|| panic!("{erreur}"));
    assert!(refus.contains("refused (7025)") && refus.contains("claude auth login"), "{refus}");
    assert!(erreur.contains(PAS_TEL_QUEL) && !erreur.contains(PRENDRE), "{erreur}");
    assert_eq!(essai.git(&["ls-remote", "--heads", "origin", "lydite/*"]), "", "{erreur}");
}

/// Six tâches, dont la première finit sur le refus de sa clé, et un `lydite stop` avant ou après lui. Trois mains
/// courent encore à ce moment : l'une finit verte, l'une en erreur, l'une sur une coupure de l'API. Les deux dernières
/// tâches attendent, une place ou l'une d'elles. Quel que soit l'ordre, aucune main ne part plus, le travail vert
/// s'assemble et se pousse, et une tâche refusée une fois la clé connue dit la clé (7025), non l'arrêt : seules les
/// deux qui attendaient, et que l'arrêt a retenues avant elle, disent l'arrêt (7024).
fn cle_refusee_et_arret_demande(nom: &str, arret_d_abord: bool) {
    let essai = Essai::neuf(nom, FOURNISSEUR);
    let (premiere, en_attente) = if arret_d_abord { ("refusee-apres-arret", 7024) } else { ("refusee", 7025) };
    let taches = [premiere, "bonne-libre", "tardive-libre", "coupee-libre", "bonne5", "bonne6<bonne-libre"];
    let lancement = essai.demarrer(&taches, &["--pr", "main"]);
    // Combien de lignes de ce type sont au fil, quand il y en a assez, ou après quarante secondes.
    let attendre = |genre: &str, assez: usize| {
        let debut = Instant::now();
        loop {
            let vues = essai.fil().matches(&format!("\"type\":\"{genre}\"")).count();
            if vues >= assez || debut.elapsed() > Duration::from_secs(40) {
                return vues;
            }
            thread::sleep(Duration::from_millis(20));
        }
    };
    let arreter = || {
        let sortie = essai.lydite().arg("stop").output().unwrap();
        assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
    };
    if arret_d_abord {
        attendre("main.debut", 4);
        arreter();
    }
    // Les trois mains qui courent ne finissent pas avant `libre` : ces refus sont de la première, et des deux tâches
    // qui attendaient.
    let refusees = attendre("vague.refus", 3);
    if !arret_d_abord {
        arreter();
    }
    let direct = dit(&essai.lydite().args(["status", "--live"]).output().unwrap());
    fs::write(essai.dir.join("libre"), "").unwrap();
    let (code, erreur) = essai.finir(lancement);

    assert_eq!((code, refusees), (Some(1), 3), "{erreur}");
    let appels = ["bonne", "coupee", "refusee", "tardive"].map(String::from).to_vec();
    assert_eq!(essai.appels(), appels, "ni relance, ni reprise, ni autre départ : {erreur}");
    for tache in [premiere, "tardive-libre", "coupee-libre"] {
        let issue = essai.issue(&erreur, tache);
        assert!(issue.contains("refused (7025): ") && issue.contains(VARIABLE), "{tache} : {issue}");
    }
    for tache in ["bonne5", "bonne6"] {
        let issue = essai.issue(&erreur, tache);
        assert!(issue.contains(&format!("refused ({en_attente}): ")), "{tache} : {issue}");
    }
    // Le direct, pendant ce temps : les trois mains qui courent, et elles seules.
    assert!(direct.contains("code Some(0)") && direct.contains("3 hands at work\n"), "{direct}");
    for (tache, court) in taches.iter().zip([false, true, true, true, false, false]) {
        let id = tache.split('<').next().unwrap();
        assert_eq!(direct.contains(&format!(" {id}, attempt 1: at work")), court, "{id} : {direct}");
    }
    // Le travail vert est pris, et se pousse.
    assert!(erreur.contains("(bonne-libre)") && erreur.contains("assembled: "), "{erreur}");
    let poussee = essai.git(&["ls-remote", "--heads", "origin", "lydite/*"]);
    assert!(poussee.contains("refs/heads/lydite/vague-"), "{poussee} : {erreur}");
}

#[test]
fn une_cle_refusee_apres_un_arret_demande_se_dit_avant_lui() {
    cle_refusee_et_arret_demande("arret-puis-cle", true);
}

#[test]
fn un_arret_demande_apres_une_cle_refusee_ne_la_cache_pas() {
    cle_refusee_et_arret_demande("cle-puis-arret", false);
}
