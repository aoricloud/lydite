//! Une variable qui nomme un descripteur par son numéro (`GIT_TRACE=5`, le canal de Node) n'arrive à aucun programme
//! que Lydite lance : ce numéro s'y fermerait, git le redonnerait à un de ses fichiers et y écrirait sa trace, et node
//! pourrait finir en erreur. De faux programmes notent leurs variables, puis jouent leur rôle. Le vrai mur n'est pas
//! joué. Linux seulement, comme `tests/heritage.rs`.
#![cfg(target_os = "linux")]

#[path = "bancs/mur_entier.rs"]
#[allow(dead_code)]
mod banc;

use banc::{Banc, Variables, chauffer, dit};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};

/// Des variables que Lydite reçoit et qu'il ôte à ce qu'il lance. Git ne connaît pas celles d'`ESSAI` : aucune trace ne
/// se mêle à l'essai.
const OTEES: [(&str, &str); 6] = [
    ("GIT_TRACE_ESSAI_TROIS", "3"),
    ("GIT_TRACE_ESSAI_NEUF", "9"),
    ("GIT_TRACE2_ESSAI_CINQ", "5"),
    ("GIT_TRACE_SHALLOW", "8"),
    ("NODE_CHANNEL_FD", "3"),
    ("NODE_CHANNEL_SERIALIZATION_MODE", "json"),
];

/// Des variables proches, qui ne nomment pas un descripteur au-dessus de 2 : elles passent comme avant.
const GARDEES: [(&str, &str); 10] = [
    ("GIT_TRACE_ESSAI_ZERO", "0"),
    ("GIT_TRACE_ESSAI_UN", "1"),
    ("GIT_TRACE_ESSAI_DEUX", "2"),
    ("GIT_TRACE_ESSAI_DIX", "10"),
    ("GIT_TRACE_ESSAI_VRAI", "true"),
    ("GIT_TRACE_ESSAI_VIDE", ""),
    ("GIT_TRACE2_ESSAI_CHEMIN", "/tmp/5"),
    ("GIT_ESSAI", "5"),
    ("ESSAI_GIT_TRACE", "5"),
    ("NODE_ESSAI", "3"),
];

/// L'URL d'`origin` : `forge.test` ne se résout jamais, et `insteadOf` la renvoie au dépôt nu.
const URL: &str = "https://forge.test/p/d";

/// La fausse main : elle rend à Lydite les réglages qu'il lui passe, dit le mur inactif, et fait la tâche du banc.
const FAUSSE_MAIN: &str = r#"
[ "$1" != --version ] || exit 0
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
printf neuf > a.txt
cat <<'FIN'
{"type":"system","subtype":"init","tools":["Bash","Edit"],"mcp_servers":[],"permissionMode":"acceptEdits"}
{"type":"result","subtype":"success","is_error":false,"result":"fait\nPREUVE: vert"}
FIN
"#;

/// Le faux `gh` : il ouvre la PR 12, sur la tête de la branche poussée.
const FAUX_GH: &str = r#"
d=$(dirname "$0")
case "$1 $2" in
  "pr create") cat > /dev/null; echo "$6" > "$d/branche" ;;
  "pr view")
    printf '{"number":12,"url":"https://forge.test/p/d/pull/12","state":"OPEN","mergeable":"MERGEABLE",'
    printf '"headRefOid":"%s"}\n' "$(git -C "$d/../depot" rev-parse "$(cat "$d/branche")")" ;;
  "run list") echo '[{"status":"completed","conclusion":"success","name":"ci","workflowName":"ci"}]' ;;
  "api --hostname") echo '{"statuses":[]}' ;;
esac
"#;

/// Un banc dont chaque faux, `git` et `gh` compris, note ses variables avant de jouer son rôle.
struct Portes {
    banc: Banc,
    releves: PathBuf,
}

impl Portes {
    fn neuf(variables: &[(&str, &str)]) -> Portes {
        let banc = Banc::neuf();
        let releves = banc.racine.join("r");
        fs::create_dir(&releves).unwrap();
        let faux = |nom: &str| format!("exec '{}' \"$@\"", banc.racine.join("faux").join(nom).display());
        let git = format!("PATH='{}' exec git \"$@\"", banc.donnees["PATH"]);
        let srt = "[ \"$1\" = --settings ] || exit 0\nshift 2\nexec \"$@\"";
        for (nom, suite) in [
            ("bwrap", faux("bwrap")),
            ("lydite-reseau", faux("lydite-reseau")),
            ("srt", srt.into()),
            ("claude", FAUSSE_MAIN.into()),
            ("gh", FAUX_GH.into()),
            ("git", git),
        ] {
            let chemin = releves.join(nom);
            let note = format!("{{ echo '== {nom}'; /usr/bin/env; }} >> '{}/notes.txt'", releves.display());
            fs::write(&chemin, format!("#!/bin/sh\n{note}\n{suite}\n")).unwrap();
            fs::set_permissions(&chemin, fs::Permissions::from_mode(0o755)).unwrap();
            chauffer(&chemin);
        }
        // La preuve note aussi : sans mur, elle n'a pas de faux devant elle.
        let plan = fs::read_to_string(banc.racine.join("p.plan")).unwrap();
        let note = format!("{{ echo '== preuve'; /usr/bin/env; }} >> '{}/notes.txt'", releves.display());
        fs::write(banc.racine.join("p.plan"), plan.replace("preuve : exit 0", &format!("preuve : {note}"))).unwrap();
        let ici = |nom: &str| releves.join(nom).display().to_string();
        let path = format!("{}:{}", releves.display(), banc.donnees["PATH"]);
        let (bwrap, reseau, srt, claude, gh) =
            (ici("bwrap"), ici("lydite-reseau"), ici("srt"), ici("claude"), ici("gh"));
        let banc = banc.avec(&[
            ("PATH", &path),
            ("LYDITE_BWRAP", &bwrap),
            ("LYDITE_RESEAU", &reseau),
            ("LYDITE_SRT", &srt),
            ("LYDITE_CLAUDE", &claude),
            ("LYDITE_GH", &gh),
        ]);
        Portes { banc: banc.avec(variables), releves }
    }

    /// `git` dans le dépôt du banc, sans ces variables ni les réglages de la personne.
    fn git(&self, args: &[&str]) -> String {
        let mut commande = Command::new("git");
        for nom in ["GIT_CONFIG_GLOBAL", "GIT_CONFIG_SYSTEM"] {
            commande.env(nom, &self.banc.donnees[nom]);
        }
        let sortie = commande.current_dir(self.banc.racine.join("depot")).args(args).output().unwrap();
        assert!(sortie.status.success(), "git {args:?} : {}", dit(&sortie));
        String::from_utf8_lossy(&sortie.stdout).trim().to_string()
    }

    /// Lydite, dans le dépôt du banc, avec le fichier `trace` du banc ouvert en écriture sur le descripteur 3.
    fn lydite(&self, args: &[&str]) -> Output {
        let mut commande = Command::new("/bin/sh");
        commande.args(["-c", "trace=$1; shift; exec \"$@\" 3>>\"$trace\"", "sh"]).arg(self.banc.racine.join("trace"));
        commande.arg(env!("CARGO_BIN_EXE_lydite")).args(args).current_dir(self.banc.racine.join("depot"));
        commande.env_clear().envs(&self.banc.donnees).output().unwrap()
    }

    /// Accepte ce profil, puis joue cette commande : ce que chaque faux a noté depuis, (son nom, ses variables).
    fn jouer(&self, profil: &str, args: &[&str]) -> (Output, Vec<(String, Variables)>) {
        fs::write(self.banc.racine.join("l").join("profils").join("p.profil"), profil).unwrap();
        let accepte = self.lydite(&["accept", "p"]);
        assert_eq!(accepte.status.code(), Some(0), "{}", dit(&accepte));
        let _ = fs::remove_file(self.releves.join("notes.txt"));
        let sortie = self.lydite(args);
        let notes = fs::read_to_string(self.releves.join("notes.txt")).unwrap();
        let une = |note: &str| {
            let (nom, variables) = note.split_once('\n').unwrap();
            let paires = variables.lines().filter_map(|ligne| ligne.split_once('='));
            (nom.to_string(), paires.map(|(nom, valeur)| (nom.to_string(), valeur.to_string())).collect())
        };
        (sortie, notes.split("== ").skip(1).map(une).collect())
    }
}

/// Ces programmes ont tous noté au moins une fois, aucun n'a reçu une des [`OTEES`], et ceux qui ne partent pas d'un
/// environnement vide ont reçu chacune des [`GARDEES`], telle quelle.
fn juger(ou: &str, notes: &[(String, Variables)], attendus: &[&str], vides: &[&str]) {
    for attendu in attendus {
        assert!(notes.iter().any(|(nom, _)| nom == attendu), "{ou} : {attendu} n'a rien noté");
    }
    for (qui, recues) in notes {
        for (nom, _) in OTEES {
            assert!(!recues.contains_key(nom), "{ou} : {qui} a reçu {nom}");
        }
        for (nom, valeur) in GARDEES {
            let attendue = (!vides.contains(&qui.as_str())).then_some(valeur);
            assert_eq!(recues.get(nom).map(String::as_str), attendue, "{ou} : {nom}, reçue par {qui}");
        }
    }
}

/// Un banc qui reçoit les deux tables.
fn aux_deux_tables() -> Portes {
    Portes::neuf(&[&OTEES[..], &GARDEES[..]].concat())
}

#[test]
fn une_vague_et_sa_pr_ne_les_donnent_ni_a_git_ni_a_gh_ni_a_la_main_ni_a_la_preuve() {
    let portes = aux_deux_tables();
    let nu = portes.banc.racine.join("distant.git").display().to_string();
    portes.git(&["init", "-q", "--bare", &nu]);
    portes.git(&["remote", "add", "origin", URL]);
    portes.git(&["config", &format!("url.{nu}.insteadOf"), URL]);
    portes.git(&["push", "-q", "origin", "HEAD:refs/heads/main"]);
    let plan = portes.banc.racine.join("p.plan").display().to_string();
    let (sortie, notes) =
        portes.jouer("sorte = claude\nmur = demande\n", &["launch", "p", "--plan", &plan, "--pr", "main"]);
    assert_eq!(sortie.status.code(), Some(0), "{}", dit(&sortie));
    juger("une vague", &notes, &["git", "gh", "claude", "preuve"], &[]);
}

#[test]
fn une_preuve_sous_un_mur_ne_les_recoit_pas() {
    let portes = aux_deux_tables();
    let plan = portes.banc.racine.join("p.plan").display().to_string();
    let args = ["rehearse", "p", "--plan", &plan, "--reference", &portes.banc.reference];
    let reseau = "reseau = exemple.test\n";
    // Le filtre part d'un environnement vide, et tout le mur d'une main entière aussi : `tests/mur_variables.rs` fige
    // ce qu'ils reçoivent.
    let natif = ["bwrap", "lydite-reseau", "preuve"];
    for (ou, profil, attendus) in [
        ("srt", "sorte = claude\nmur = exige\n".to_string(), &["srt", "preuve"][..]),
        ("le mur natif", portes.banc.claude(""), &["bwrap", "preuve"]),
        ("le mur d'une main entière", portes.banc.entier(reseau), &natif),
    ] {
        let (sortie, notes) = portes.jouer(&profil, &args);
        assert_eq!(sortie.status.code(), Some(0), "{ou} : {}", dit(&sortie));
        juger(ou, &notes, attendus, if ou == "le mur d'une main entière" { &natif } else { &[] });
    }
}

#[test]
fn doctor_ne_les_donne_pas() {
    let portes = aux_deux_tables();
    let (_, notes) = portes.jouer("sorte = claude\nmur = exige\n", &["doctor", "p"]);
    juger("doctor", &notes, &["git", "gh", "claude", "srt"], &[]);
}

#[test]
fn une_trace_de_git_qui_nomme_un_numero_ne_casse_rien_dans_le_depot() {
    // Le descripteur 3 est ouvert, comme le veut qui pose cette variable. Fermé pour git par le premier lancement, il
    // servirait au fichier que git écrit, l'index ou une branche, et la trace s'y mettrait : la vague s'arrêterait sur
    // un index illisible.
    let portes = Portes::neuf(&[("GIT_TRACE_PACK_ACCESS", "3")]);
    // Git ne trace la lecture d'un paquet que s'il y en a un.
    portes.git(&["gc", "-q"]);
    let plan = portes.banc.racine.join("p.plan").display().to_string();
    let (sortie, _) = portes.jouer("sorte = claude\nmur = demande\n", &["launch", "p", "--plan", &plan]);
    let dit = dit(&sortie);
    let branches = portes.git(&["for-each-ref", "--format=%(refname) %(objecttype)"]);
    assert!(branches.lines().count() >= 2 && branches.lines().all(|b| b.ends_with(" commit")), "{branches}\n{dit}");
    portes.git(&["fsck", "--full", "--strict"]);
    assert_eq!(sortie.status.code(), Some(0), "{dit}");
}
