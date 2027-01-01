//! Les gestes git de Kraken : les réglages qu'il pose sur chacun, l'identité qu'il donne aux commits, les variables de
//! dépôt qu'il ôte de l'enfant, et les façons de le jouer. [`geste`] est la seule façon dont Kraken lance git dans le
//! dépôt visé ou un de ses worktrees ; [`faire`] et [`faire_borne`] le jouent, et disent ce qui a été vu quand git
//! refuse.

use std::borrow::Cow;
use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::branchements::github::GIT_FORGE;
use crate::coeur::empreinte::{hex, sha256};
use crate::coeur::erreur::{Code, Refus, nommee};
use crate::coeur::lecons::{self, Lecon};

/// Le git-dir et le work-tree de chaque worktree que Kraken a posé, lus à sa pose, avant toute main, et rangés sous le
/// chemin où il l'a posé : [`geste`] les passe à git au lieu de suivre le fichier `.git` du worktree, que la main peut
/// réécrire vers un autre dépôt.
static LIEUX: Mutex<Vec<(PathBuf, PathBuf, PathBuf)>> = Mutex::new(Vec::new());

/// Les lieux rangés, même après une panique qui les tenait : chaque écriture y est entière.
pub(crate) fn lieux() -> MutexGuard<'static, Vec<(PathBuf, PathBuf, PathBuf)>> {
    LIEUX.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Les réglages que Kraken pose en tête de chacun de ses gestes git : la ligne de commande l'emporte sur toute la
/// configuration de git, celle que le dépôt visé porte comme celle qu'un bac lui ajouterait.
///
/// - `core.hooksPath=/dev/null` : aucun crochet ne se trouve, donc aucun ne joue. `git worktree add` joue
///   `post-checkout` et `reference-transaction`, `update-ref` joue `reference-transaction`, et un crochet se lit dans
///   le dépôt, ou dans un bac sous un `core.hooksPath` relatif : Kraken le jouerait hors du mur, avec les droits de
///   l'humain. C'est le principe de `disableAllHooks`, étendu à tous les gestes de Kraken.
/// - `core.fsmonitor=false` : le programme que nomme `core.fsmonitor` tournerait de même hors du mur, lancé par
///   `status`, `diff`, `ls-files`, `add`, `commit`, `reset` et `clean`, crochets coupés ou non. Le couper ne coûte que
///   de la vitesse.
/// - `commit.gpgsign=false` : un commit ou une fusion de Kraken n'est pas signé, et ne lance pas le programme de
///   signature du dépôt.
/// - `core.longpaths=true` : sous Windows, git refuse sans lui un chemin de plus de 260 caractères (« Filename too
///   long »), et un bac en porte vite, sous le `target` d'un projet par exemple, que `git worktree remove` efface avec
///   lui. Ailleurs, il ne change rien.
/// - `gc.auto=0` et `maintenance.auto=false` : une fusion de Kraken ne lance pas de `git gc` détaché, dont le dossier
///   courant serait le worktree de la vague et que la mise à mort des restes de la preuve d'après tuerait en plein
///   travail.
/// - `core.safecrlf=false` : sous le `core.autocrlf=true` d'une personne, son `core.safecrlf=true` ferait échouer
///   `git add` de tout fichier en LF (« LF would be replaced by CRLF »), et les copies sont en LF ([`FINS_DE_LIGNE`]).
///   Le prix, pour toute personne à `core.safecrlf=true` : git convertit sans le dire un fichier qu'il refusait, aux
///   fins de ligne mêlées par exemple.
/// - `core.ignoreStat=false` : sous le `core.ignoreStat=true` d'une personne, git marquerait `assume-unchanged` chaque
///   fichier d'un bac à sa pose, et tairait ensuite ce qui y change ([`changes_caches`]).
/// - `merge.directoryRenames=conflict`, le réglage d'office de git : sous le `true` d'une personne, une fusion déplace
///   sans rien dire un fichier ajouté par une tâche dans un dossier qu'une autre a renommé, à un chemin que rien n'a
///   jugé (`outils/hooks.json` devient `.agents/hooks.json`). C'est un conflit, que la personne lit (7007). Pas
///   `false` : le fichier resterait seul dans l'ancien dossier, sans un mot. Le prix, pour une personne à `true` ou à
///   `false` : toute fusion qui passait ainsi devient ce conflit.
const REGLAGES: [&str; 18] = [
    "-c",
    "core.hooksPath=/dev/null",
    "-c",
    "core.fsmonitor=false",
    "-c",
    "commit.gpgsign=false",
    "-c",
    "core.longpaths=true",
    "-c",
    "gc.auto=0",
    "-c",
    "maintenance.auto=false",
    "-c",
    "core.safecrlf=false",
    "-c",
    "core.ignoreStat=false",
    "-c",
    "merge.directoryRenames=conflict",
];

/// Les fins de ligne du commit, que [`geste`] pose juste après les `REGLAGES` aux seuls gestes qui écrivent des
/// fichiers dans une copie (`worktree add`, `reset`, `merge`, `restore` et `checkout-index`, que dit
/// [`ecrit_des_fichiers`]) : la copie a les octets du commit, sous Windows comme sous Linux, quoi que la configuration
/// de git de la personne dise. Git pour Windows pose `core.autocrlf=true` : sans cela, toute copie y aurait des CRLF,
/// que la preuve lirait.
///
/// Il faut les deux réglages. Sous `core.autocrlf=false` seul, un fichier que `.gitattributes` dit `text` ou
/// `text=auto` prend encore la fin de ligne de `core.eol`, ou celle du système, CRLF sous Windows. Un attribut
/// l'emporte sur tout réglage : un dépôt qui demande `eol=crlf` pour un fichier l'a en CRLF, sous Linux comme sous
/// Windows, comme avant. Il le faut maintenant à un fichier que git garde en LF et qu'un outil réécrit en CRLF : sans
/// lui, `git status` le dit changé, à sa taille.
///
/// Les gestes qui lisent le travail d'une main (`add`, `status`, `diff`, et `worktree remove`, qui regarde lui aussi)
/// ne les portent pas, exprès. La main joue git sous les réglages de la personne : un fichier qu'elle remet par
/// `git checkout` ou `git stash pop` a des CRLF dans son bac. Lu sous `core.autocrlf=false`, il peut passer pour
/// changé (7013), et le gel le commiterait en CRLF.
// raccourci : un fichier que le git de la personne réécrit, par une main dans son bac ou par une preuve dans la copie
// de la vague, y garde ses CRLF, que la preuve d'après lit (`reset --hard` ne remet pas toujours un fichier que
// l'index croit à jour). Pour monter : donner `core.autocrlf=input` à ces processus (`GIT_CONFIG_COUNT`), pour la
// personne qui est à `true` seulement. Pas `false` : un fichier que la main commite en CRLF y entrerait tel quel.
const FINS_DE_LIGNE: [&str; 4] = ["-c", "core.autocrlf=false", "-c", "core.eol=lf"];

/// Vrai si le geste, d'après ses premiers mots, écrit des fichiers dans une copie ([`FINS_DE_LIGNE`]).
fn ecrit_des_fichiers(args: &[&str]) -> bool {
    matches!(args, ["worktree", "add", ..] | ["reset" | "merge" | "restore" | "checkout-index", ..])
}

/// L'identité des commits et des fusions de Kraken, posée sur l'enfant git de chaque geste et sur le processus de
/// chaque main (claude.rs) : elle l'emporte sur `user.name` et `user.email`, `-c` compris, et sur un environnement
/// hérité. Les commits de la main ne portent ni le nom ni l'adresse de l'humain.
pub(crate) const IDENTITE: [(&str, &str); 4] = [
    ("GIT_AUTHOR_NAME", "lydite"),
    ("GIT_AUTHOR_EMAIL", "lydite@invalid"),
    ("GIT_COMMITTER_NAME", "lydite"),
    ("GIT_COMMITTER_EMAIL", "lydite@invalid"),
];

/// Les variables de git qui désignent, à la place de ceux du dossier d'un geste, un dépôt, un arbre de travail, un
/// index, un espace de noms ou des objets (`GIT_ALTERNATE_OBJECT_DIRECTORIES` : un commit fait sous elle n'écrit pas
/// les objets que l'autre dépôt a déjà, et le dépôt visé les perd quand l'autre disparaît), ou qui portent la
/// configuration d'un git parent (`GIT_CONFIG_PARAMETERS` et `GIT_CONFIG_COUNT`, dont `GIT_CONFIG_KEY_<n>` et
/// `GIT_CONFIG_VALUE_<n>` sont inertes sans le second) ou le dossier de ses programmes (`GIT_EXEC_PATH`) : `geste` les
/// ôte de l'enfant, et `retire_de_l_env` (processus.rs) de la main et de sa preuve. Lancé d'un crochet, d'un alias `!`
/// de git ou d'un shell qui les exporte, Kraken les hériterait, et chaque geste (`reset --hard`, `clean`, `merge`,
/// `add -A`) jouerait dans le dépôt qu'elles visent, quel que soit son dossier, avec la configuration et les programmes
/// qu'elles portent : la branche, l'index ou l'arbre d'un autre dépôt perdus. Les fichiers de l'humain,
/// `GIT_CONFIG_GLOBAL` et `GIT_CONFIG_SYSTEM`, n'en sont pas : ils passent partout.
pub(crate) const VARIABLES_DE_DEPOT: [&str; 10] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_NAMESPACE",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_CONFIG_PARAMETERS",
    "GIT_CONFIG_COUNT",
    "GIT_EXEC_PATH",
];

/// Les variables de git qui changent la lecture des pathspecs : `geste` les ôte de l'enfant. Les refus 7006 (un
/// `.claude/` ajouté par une main) et 7021 (un fichier qui s'exécute à l'ouverture de la branche) lisent les chemins
/// par des pathspecs à magie (`:(icase,glob)…`, `:(exclude,icase,glob)…`, `:(icase,literal)…`) : avec
/// `GIT_LITERAL_PATHSPECS=1` dans l'environnement de Kraken, git les lirait mot pour mot, ne trouverait rien, et ces
/// deux refus se tairaient. Elles ne nomment pas de dépôt : elles ne vont pas dans `VARIABLES_DE_DEPOT`, que
/// `retire_de_l_env` (processus.rs) retire aussi pour la main.
pub(crate) const VARIABLES_DE_PATHSPEC: [&str; 4] =
    ["GIT_LITERAL_PATHSPECS", "GIT_GLOB_PATHSPECS", "GIT_NOGLOB_PATHSPECS", "GIT_ICASE_PATHSPECS"];

/// Un geste git de Kraken dans `dir`, le dépôt visé ou un de ses worktrees : la seule façon dont Kraken y lance git
/// (ses racines, le bac, `sans_claude`, l'assemblage, la branche de la vague). Chaque commande porte les `REGLAGES` et
/// l'`IDENTITE`, qui ne servent qu'aux commits et aux fusions mais, posés partout, laissent une seule façon de faire et
/// nomment Kraken dans les reflogs. Aucune ne reçoit les `VARIABLES_DE_DEPOT` ni les `VARIABLES_DE_PATHSPEC` de
/// l'environnement de Kraken (un appelant qui veut une lecture des chemins mot pour mot la pose après coup). Rien ne
/// s'écrit dans la configuration de git. Dans un worktree que Kraken a posé ([`crate::branchements::bac::poser`]), le
/// geste porte `--git-dir` et `--work-tree` lus à la pose, et ne suit pas le `.git` du worktree, qu'une main peut
/// réécrire vers un autre dépôt ; un geste dans le dépôt visé lui-même suit son dossier.
pub(crate) fn geste(dir: &Path, args: &[&str]) -> Command {
    let mut git = Command::new("git");
    git.current_dir(dir).args(REGLAGES);
    if ecrit_des_fichiers(args) {
        git.args(FINS_DE_LIGNE);
    }
    if matches!(args, ["worktree", "add", ..]) {
        git.args(ENTIER);
    }
    if let Some((_, git_dir, work_tree)) = lieux().iter().find(|(chemin, ..)| chemin == dir) {
        git.args(ENTIER).arg("--git-dir").arg(git_dir).arg("--work-tree").arg(work_tree);
    }
    git.args(args).envs(IDENTITE).envs(SANS_QUESTION);
    for nom in VARIABLES_DE_DEPOT {
        git.env_remove(nom);
    }
    for nom in VARIABLES_DE_PATHSPEC {
        git.env_remove(nom);
    }
    git
}

/// Une copie de Lydite a tous les fichiers du commit, même si le dépôt visé est en `sparse-checkout` : la preuve lit ce
/// que la branche portera, et git n'y marque aucun fichier de lui-même. Aux seuls gestes dans une copie posée, et à sa
/// pose : le dépôt de la personne garde ce qu'il extrait, et sa configuration. Le git d'une main la lit encore : s'il
/// remet la zone dans son bac, ce qui part porte la marque, et se refuse ([`changes_caches`]).
// raccourci : dans un très gros dépôt, chaque copie coûte le disque et le temps d'une extraction entière ; monter (n'y
// extraire que ce que la preuve lit) si ce prix empêche une vague
const ENTIER: [&str; 2] = ["-c", "core.sparseCheckout=false"];

/// Aucun geste ne pose de question au terminal : dans un clone partiel, tout geste qui lit un fichier absent va le
/// chercher, et attendrait un mot de passe.
const SANS_QUESTION: [(&str, &str); 2] = [("GIT_TERMINAL_PROMPT", "0"), ("GCM_INTERACTIVE", "never")];

/// Joue un geste : la sortie standard de git s'il réussit ; sinon ce qui a été vu, qui commence par la commande et son
/// dossier (la sortie de git peut être vide), puis ce que git a dit, ou pourquoi il n'a pas pu partir.
pub(crate) fn faire(mut geste: Command) -> Result<String, String> {
    let sortie = geste.output().map_err(|e| format!("cannot start {}: {e}", decrire(&geste)))?;
    if !sortie.status.success() {
        return Err(echec(&geste, &sortie));
    }
    Ok(String::from_utf8_lossy(&sortie.stdout).into_owned())
}

/// Joue un geste en octets, car un chemin n'est pas toujours de l'UTF-8 : `entree` sur son entrée standard, que git lit
/// avant d'écrire, et sa sortie telle quelle. Les mêmes erreurs que [`faire`].
fn faire_en_octets(mut geste: Command, entree: &[u8]) -> Result<Vec<u8>, String> {
    let tuyaux = geste.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut enfant = tuyaux.spawn().map_err(|e| format!("cannot start {}: {e}", decrire(&geste)))?;
    // Un git qui s'arrête avant d'avoir tout lu ferme le tuyau : son statut, lu ensuite, dit pourquoi.
    let ecrit = enfant.stdin.take().map_or(Ok(()), |mut tuyau| tuyau.write_all(entree));
    let sortie = enfant.wait_with_output().map_err(|e| format!("cannot read {}: {e}", decrire(&geste)))?;
    if !sortie.status.success() {
        return Err(echec(&geste, &sortie));
    }
    ecrit.map_err(|e| format!("cannot write to {}: {e}", decrire(&geste)))?;
    Ok(sortie.stdout)
}

/// Joue un geste dont la sortie standard peut être immense : en garde `garde` octets et compte le reste sans le garder.
/// La sortie d'erreur se lit à part, en même temps, pour qu'un git qui la remplit pendant qu'on lit sa sortie ne s'y
/// bloque pas. Un lancement impossible rend `cannot start …` ; un git qui refuse rend le texte d'`echec` :
/// sa sortie d'erreur entière, jamais sa sortie standard (elle peut porter des lignes d'un diff, donc une clé), puis le
/// nombre d'octets qu'il y a écrits, gardés ou non, quand il en a écrit.
#[expect(clippy::expect_used, reason = "tuyaux demandés au lancement de l'enfant")]
pub(crate) fn faire_borne(mut geste: Command, garde: usize) -> Result<(Vec<u8>, u64), String> {
    let mut enfant = geste
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot start {}: {e}", decrire(&geste)))?;
    let mut sortie = enfant.stdout.take().expect("stdout en tuyau");
    let mut erreur = enfant.stderr.take().expect("stderr en tuyau");
    let lecteur = std::thread::spawn(move || {
        let mut texte = Vec::new();
        erreur.read_to_end(&mut texte).map(|_| texte)
    });
    let mut gardes = Vec::with_capacity(garde);
    let mut borne = (&mut sortie).take(garde as u64);
    borne.read_to_end(&mut gardes).map_err(|e| format!("cannot read {}: {e}", decrire(&geste)))?;
    let reste = io::copy(&mut sortie, &mut io::sink()).map_err(|e| format!("cannot read {}: {e}", decrire(&geste)))?;
    let statut = enfant.wait().map_err(|e| format!("cannot wait for {}: {e}", decrire(&geste)))?;
    let erreur = lecteur
        .join()
        .map_err(|_| format!("cannot read the error output of {}: the thread died", decrire(&geste)))?
        .map_err(|e| format!("cannot read the error output of {}: {e}", decrire(&geste)))?;
    let total = gardes.len() as u64 + reste;
    if !statut.success() {
        let mut vu = echec(&geste, &Output { status: statut, stdout: Vec::new(), stderr: erreur });
        if total > 0 {
            vu.push_str(&format!("; {total} bytes on the standard output, not shown"));
        }
        return Err(vu);
    }
    Ok((gardes, total))
}

/// Le geste, pour une preuve : `git <arguments> dans <dossier>`, sans les `REGLAGES` que porte chacun, ni les
/// `FINS_DE_LIGNE` que portent ceux qui écrivent des fichiers.
pub(crate) fn decrire(geste: &Command) -> String {
    let mut args: Vec<_> = geste.get_args().skip(REGLAGES.len()).map(OsStr::to_string_lossy).collect();
    if args.starts_with(&FINS_DE_LIGNE.map(Cow::Borrowed)) {
        args.drain(..FINS_DE_LIGNE.len());
    }
    if args.starts_with(&ENTIER.map(Cow::Borrowed)) {
        args.drain(..ENTIER.len());
    }
    if args.first().is_some_and(|arg| arg == "--git-dir") {
        args.drain(..4);
    }
    let dir = geste.get_current_dir().map_or_else(String::new, |dir| dir.display().to_string());
    format!("git {} in {dir}", args.join(" "))
}

/// Un geste que git a refusé : la commande et son dossier, son statut, puis ce que git a écrit.
fn echec(geste: &Command, sortie: &Output) -> String {
    let (erreur, texte) = (String::from_utf8_lossy(&sortie.stderr), String::from_utf8_lossy(&sortie.stdout));
    format!("{} failed ({}): {}", decrire(geste), sortie.status, format!("{erreur}{texte}").trim())
}

/// Les racines du dépôt visé : son dossier de tête et son git commun, en chemins absolus, que dit
/// `git rev-parse --path-format=absolute --show-toplevel --git-common-dir`, lancé par [`geste`] : sous un `GIT_DIR`
/// hérité, git rendrait le git commun d'un autre dépôt, que `borner` donnerait en lecture à la main. Un dépôt qui n'est
/// pas un dossier qui existe est le refus 6002, avant tout geste git ; git qui ne part pas, le refus 6006, qui le
/// nomme ; git qui ne connaît pas le dépôt, le refus 6003, qui porte sa sortie. Rien n'est créé.
pub(crate) fn racines(depot: &Path) -> Result<(PathBuf, PathBuf), Refus> {
    if !depot.is_dir() {
        return Err(Refus::new(
            Code::DepotIntrouvable,
            format!("{} is not a folder that exists", depot.display()),
            "Run Lydite from the target repository, or give it with --repo <path>.",
        ));
    }
    let git = geste(depot, &["rev-parse", "--path-format=absolute", "--show-toplevel", "--git-common-dir"])
        .output()
        .map_err(|e| nommee(e, format!("cannot start git in {}", depot.display())))?;
    let sortie = String::from_utf8_lossy(&git.stdout);
    match sortie.lines().collect::<Vec<_>>()[..] {
        [tete, commun] if git.status.success() => Ok((tete.into(), commun.into())),
        _ => Err(Refus::new(
            Code::BacImpossible,
            format!(
                "git rev-parse in {} failed ({}): {}",
                depot.display(),
                git.status,
                String::from_utf8_lossy(&git.stderr).trim()
            ),
            "Target a git repository, from its folder or with --repo <path>, then run again.",
        )),
    }
}

/// Le dossier de Kraken est hors du dépôt visé, dont `racine` est le dossier de tête : les deux chemins canonisés, le
/// dossier, qui peut ne pas exister encore, par son plus proche ancêtre qui existe. Un dossier sous le dépôt, ou qui
/// porte `..`, est le refus 6015 ; une canonisation ratée, le refus 6006. Rien n'est créé.
pub(crate) fn hors_du_depot(racine: &Path, dossier: &Path) -> Result<(), Refus> {
    let refus = |preuve: String| {
        Refus::new(
            Code::DossierSousLeDepot,
            preuve,
            "Set LYDITE_DOSSIER to an absolute path outside the target repository, then run again.",
        )
    };
    if dossier.components().any(|composant| composant == Component::ParentDir) {
        return Err(refus(format!("the state folder {} contains \"..\"", dossier.display())));
    }
    let depot = fs::canonicalize(racine)
        .map_err(|e| nommee(e, format!("canonical path of the repository {}", racine.display())))?;
    if canonique(dossier)?.starts_with(&depot) {
        return Err(refus(format!(
            "the state folder {} is under the target repository {}",
            dossier.display(),
            racine.display()
        )));
    }
    Ok(())
}

/// Les leçons du commit `base` du dépôt `depot`, lues par git (`.agents/skills/<nom>/SKILL.md`), jamais dans un bac,
/// dans l'ordre des noms, puis le nom des savoir-faire ordinaires (`lecons::est_une_lecon`), qu'elle ne juge pas.
/// L'arbre se lit depuis la racine du dépôt (`--full-tree`), même si `depot` est un sous-dossier : sans cela `ls-tree`
/// y lirait depuis ce sous-dossier et ne trouverait aucune leçon. Une leçon fausse est le refus 6031, qui nomme son
/// chemin ; un git qui ne les dit pas, le refus 6006.
pub(crate) fn lecons_du_commit(depot: &Path, base: &str) -> Result<(Vec<Lecon>, Vec<String>), Refus> {
    let illisible = |vu: String| {
        Refus::new(
            Code::EntreeSortie,
            vu,
            "Check that git starts in the target repository and reads the base there, then run again.",
        )
    };
    let args = ["ls-tree", "-r", "-z", "--name-only", "--full-tree", base, "--", ".agents/skills"];
    let sortie = faire(geste(depot, &args)).map_err(illisible)?;
    let mut fichiers: Vec<(&str, &str)> = sortie
        .split('\0')
        .filter_map(|chemin| {
            let nom = chemin.strip_prefix(".agents/skills/")?.strip_suffix("/SKILL.md")?;
            (!nom.is_empty() && !nom.contains('/')).then_some((nom, chemin))
        })
        .collect();
    fichiers.sort();
    let (mut lecons, mut ordinaires) = (Vec::new(), Vec::new());
    for (nom, chemin) in fichiers {
        let objet = format!("{base}:{chemin}");
        let (octets, _) =
            faire_borne(geste(depot, &["cat-file", "blob", &objet]), lecons::LECTURE_MAX).map_err(illisible)?;
        if !lecons::est_une_lecon(&octets) {
            ordinaires.push(nom.to_string());
            continue;
        }
        let lecon = lecons::lire(nom, &octets)
            .map_err(|refus| Refus::new(refus.code, format!("{chemin}: {}", refus.preuve), refus.correction))?;
        lecons.push(lecon);
    }
    Ok((lecons, ordinaires))
}

/// La borne de la lecture d'un fichier épinglé (`sha256` du plan) : 64 Mio. Au-delà, le fichier est trop lourd, et
/// n'est pas lu en entier.
pub(crate) const BORNE_EMPREINTE: u64 = 64 * 1024 * 1024;

/// Où git garde le fichier qu'on lui demande : l'index du bac, ou un commit.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Arbre<'a> {
    Index,
    Commit(&'a str),
}

/// Ce que git garde d'un fichier ([`empreinte_gardee`]).
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Gardee {
    /// Un fichier ordinaire : le SHA-256 (64 hexadécimaux minuscules) des octets que git en garde.
    Empreinte(String),
    /// Git n'a aucune entrée à ce chemin.
    Absent,
    /// Une entrée qui n'est pas un fichier ordinaire (un lien symbolique, un sous-dépôt, un dossier) : son mode.
    PasOrdinaire(String),
    /// Un fichier de plus que la borne : il n'est pas lu en entier.
    TropLourd,
}

/// Ce que git garde du fichier `chemin`, dans l'index du bac ou dans un commit : la seule lecture d'un fichier épinglé,
/// la même à la fin d'une tentative et au gel. Elle n'ouvre jamais un fichier du bac, qu'une main a écrit : elle
/// demande à git l'entrée du chemin (`ls-files -s` pour l'index, `ls-tree` pour un commit), sans entrée le fichier est
/// absent, et un mode autre que 100644 ou 100755 n'est pas un fichier ordinaire ; puis elle lit l'objet par
/// `cat-file blob`, borné à `borne` octets (au-delà, le fichier est trop lourd), et en prend le SHA-256.
///
/// Le chemin se donne à git à la lettre (`GIT_LITERAL_PATHSPECS`, que `geste` ôte), et les objets se lisent sans les
/// remplacements que le dépôt déclare (`GIT_NO_REPLACE_OBJECTS`, comme les gestes de la forge). Un git qui échoue est
/// une erreur, jamais un fichier absent.
pub(crate) fn empreinte_gardee(bac: &Path, arbre: Arbre<'_>, chemin: &str, borne: u64) -> Result<Gardee, String> {
    Ok(match octets_gardes(bac, arbre, chemin, borne)? {
        OctetsGardes::Octets(octets) => Gardee::Empreinte(hex(&sha256(&octets))),
        OctetsGardes::Absent => Gardee::Absent,
        OctetsGardes::PasOrdinaire(mode) => Gardee::PasOrdinaire(mode),
        OctetsGardes::TropLourd => Gardee::TropLourd,
    })
}

/// Ce que git garde d'un fichier, en octets ([`octets_gardes`]) : [`Gardee`], avec les octets à la place de leur
/// empreinte.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum OctetsGardes {
    /// Un fichier ordinaire : les octets que git en garde.
    Octets(Vec<u8>),
    /// Git n'a aucune entrée à ce chemin.
    Absent,
    /// Une entrée qui n'est pas un fichier ordinaire : son mode.
    PasOrdinaire(String),
    /// Un fichier de plus que la borne : il n'est pas lu en entier.
    TropLourd,
}

/// Les octets que git garde du fichier `chemin`, dans l'index du bac ou dans un commit : la lecture que
/// [`empreinte_gardee`] fait, et dont elle prend l'empreinte. Mêmes gestes, même borne, mêmes erreurs : elle n'ouvre
/// jamais un fichier du bac, et un git qui échoue est une erreur, jamais un fichier absent.
pub(crate) fn octets_gardes(bac: &Path, arbre: Arbre<'_>, chemin: &str, borne: u64) -> Result<OctetsGardes, String> {
    let mut entrees = match arbre {
        Arbre::Index => geste(bac, &["ls-files", "-s", "-z", "--", chemin]),
        Arbre::Commit(commit) => geste(bac, &["ls-tree", "-z", commit, "--", chemin]),
    };
    entrees.envs(GIT_FORGE).env("GIT_LITERAL_PATHSPECS", "1");
    let sortie = faire(entrees)?;
    let mut trouvees = entrees_du_chemin(&sortie, chemin, matches!(arbre, Arbre::Index));
    let Some((mode, objet)) = trouvees.next() else { return Ok(OctetsGardes::Absent) };
    if trouvees.next().is_some() || (mode != "100644" && mode != "100755") {
        return Ok(OctetsGardes::PasOrdinaire(mode));
    }
    let mut lire = geste(bac, &["cat-file", "blob", &objet]);
    lire.envs(GIT_FORGE);
    let garde = usize::try_from(borne.saturating_add(1)).unwrap_or(usize::MAX);
    let (octets, total) = faire_borne(lire, garde)?;
    if total > borne {
        return Ok(OctetsGardes::TropLourd);
    }
    Ok(OctetsGardes::Octets(octets))
}

/// Les entrées que `ls-files -s -z` (`index` vrai : `<mode> <objet> <étape>\t<chemin>`) ou `ls-tree -z`
/// (`<mode> <type> <objet>\t<chemin>`) a rendues pour `chemin`, chacune `(mode, objet)`. Git rend aussi ce qui est sous
/// un dossier que `chemin` nomme, et rien d'autre que ce chemin ne compte.
fn entrees_du_chemin<'a>(sortie: &'a str, chemin: &'a str, index: bool) -> impl Iterator<Item = (String, String)> + 'a {
    sortie.split('\0').filter_map(move |entree| {
        let (champs, nom) = entree.split_once('\t')?;
        let [mode, deuxieme, troisieme] = champs.split(' ').collect::<Vec<_>>()[..] else { return None };
        let objet = if index { deuxieme } else { troisieme };
        (nom == chemin).then(|| (mode.to_string(), objet.to_string()))
    })
}

/// L'entrée que l'index du bac a au fichier `chemin` : `Ok(Some((mode, objet)))`, `Ok(None)` sans entrée, une erreur si
/// git échoue ou si le chemin a plus d'une entrée (un conflit en porte plusieurs, une par étape). Elle lit comme
/// [`empreinte_gardee`] : `ls-files -s -z` par [`geste`], sans les remplacements d'objets que le dépôt déclare
/// (`GIT_FORGE`), le chemin donné à git à la lettre (`GIT_LITERAL_PATHSPECS`), jamais un fichier du bac ouvert par
/// Lydite. Elle ne juge pas le mode, que l'appelant juge.
pub(crate) fn entree_de_l_index(bac: &Path, chemin: &str) -> Result<Option<(String, String)>, String> {
    let mut entrees = geste(bac, &["ls-files", "-s", "-z", "--", chemin]);
    entrees.envs(GIT_FORGE).env("GIT_LITERAL_PATHSPECS", "1");
    let sortie = faire(entrees)?;
    let mut trouvees = entrees_du_chemin(&sortie, chemin, true);
    let premiere = trouvees.next();
    if trouvees.next().is_some() {
        return Err(format!("the index of {} has more than one entry for {chemin:?}", bac.display()));
    }
    Ok(premiere)
}

/// Les fichiers d'un worktree que l'index marque, chacun avec sa marque, telle que `git ls-files -v` la dit : une
/// minuscule pour `assume-unchanged`, `S` pour `skip-worktree`, `s` pour les deux.
fn marques(worktree: &Path) -> Result<Vec<(u8, Vec<u8>)>, String> {
    let sortie = faire_en_octets(geste(worktree, &["ls-files", "-v", "-z"]), &[])?;
    let entrees = sortie.split(|octet| *octet == 0).filter_map(|entree| Some((*entree.first()?, entree.get(2..)?)));
    let marquees = entrees.filter(|(marque, _)| marque.is_ascii_lowercase() || *marque == b'S');
    Ok(marquees.map(|(marque, chemin)| (marque, chemin.to_vec())).collect())
}

fn suppose(marque: u8) -> bool {
    marque.is_ascii_lowercase()
}

fn saute(marque: u8) -> bool {
    marque.eq_ignore_ascii_case(&b'S')
}

/// Ôte une marque de l'index d'un worktree, ou de la copie `index`, par cette `option` d'`update-index`. Tous d'un
/// coup, par l'entrée standard : chaque `update-index` récrit l'index entier.
fn oter(worktree: &Path, option: &str, chemins: &[Vec<u8>], index: Option<&Path>) -> Result<(), String> {
    if chemins.is_empty() {
        return Ok(());
    }
    let mut commande = geste(worktree, &["update-index", option, "-z", "--stdin"]);
    commande.envs(index.map(|index| ("GIT_INDEX_FILE", index)));
    faire_en_octets(commande, &chemins.join(&0)).map(drop)
}

/// Les chemins, sous `pathspecs`, dont une marque de l'index d'un worktree (`assume-unchanged`, `skip-worktree`) cache
/// à git un changement ou un effacement, triés. Sous elles, `status` et `diff` le taisent, et `add -A` l'oublie en
/// rendant 0, quand la preuve lit le worktree. Aucun contenu n'est rendu, et ces marques ne s'ôtent que d'une copie de
/// l'index, celles qui ne cachent rien comprises : une main peut en poser une sur un fichier que seule la preuve
/// remplira, d'un mot de passe local par exemple, et le gel prendrait ce fichier si sa marque avait été ôtée.
///
/// Git n'en pose aucune dans une copie de Lydite ([`ENTIER`]), sauf sous le `core.ignoreStat=true` d'une personne, où
/// le git d'une main marque `assume-unchanged` chaque fichier qu'il met à jour (`add`, `checkout`) : rien ne la
/// distingue de celle qu'une preuve pose sur un secret, elle suit la même règle, et la relance l'ôte.
pub(crate) fn changes_caches(worktree: &Path, pathspecs: &[&str]) -> Result<Vec<String>, String> {
    let caches = caches(worktree, pathspecs)?;
    let mut caches: Vec<String> = caches.iter().map(|chemin| String::from_utf8_lossy(chemin).into_owned()).collect();
    caches.sort();
    Ok(caches)
}

/// Les fichiers marqués que `marque` choisit.
fn choisis(marques: &[(u8, Vec<u8>)], marque: impl Fn(u8) -> bool) -> Vec<Vec<u8>> {
    marques.iter().filter(|(lue, _)| marque(*lue)).map(|(_, chemin)| chemin.clone()).collect()
}

/// Ôte les deux marques de tout fichier d'un worktree que `reset --hard` va remettre : sous `skip-worktree`, il
/// laisserait ce qui est au disque ; sous `assume-unchanged`, il refuserait un fichier changé que le commit visé a
/// autrement que l'index.
pub(crate) fn tout_montrer(worktree: &Path) -> Result<(), String> {
    let marques = marques(worktree)?;
    let (supposes, sautes) = (choisis(&marques, suppose), choisis(&marques, saute));
    oter(worktree, "--no-assume-unchanged", &supposes, None)?;
    oter(worktree, "--no-skip-worktree", &sautes, None)
}

/// Les chemins de [`changes_caches`], en octets.
fn caches(worktree: &Path, pathspecs: &[&str]) -> Result<Vec<Vec<u8>>, String> {
    let marques = marques(worktree)?;
    let (supposes, sautes) = (choisis(&marques, suppose), choisis(&marques, saute));
    let marques: HashSet<&Vec<u8>> = supposes.iter().chain(&sautes).collect();
    if marques.is_empty() {
        return Ok(Vec::new());
    }
    // Ce que git dit de ces fichiers sans leur marque, ôtée d'une copie de l'index : celui du worktree n'est pas écrit,
    // et rien n'est à remettre.
    let index = faire(geste(worktree, &["rev-parse", "--path-format=absolute", "--git-path", "index"]))?;
    let index = Path::new(index.trim_end_matches(['\r', '\n']));
    let copie = index.with_extension("lydite");
    copier_l_index(index, &copie).map_err(|e| format!("cannot copy the index {}: {e}", index.display()))?;
    let mut statut = geste(worktree, &["status", "--porcelain=v1", "-z", "--untracked-files=no", "--no-renames", "--"]);
    statut.args(pathspecs).env("GIT_INDEX_FILE", &copie);
    let vu = oter(worktree, "--no-assume-unchanged", &supposes, Some(&copie))
        .and_then(|()| oter(worktree, "--no-skip-worktree", &sautes, Some(&copie)))
        .and_then(|()| faire_en_octets(statut, &[]));
    let _ = fs::remove_file(&copie);
    // Chaque entrée est `<index><worktree> <chemin>` : le second signe dit ce que le worktree a de plus que l'index.
    let vu = vu?;
    let changes = vu.split(|octet| *octet == 0).filter(|entree| entree.get(1).is_some_and(|etat| *etat != b' '));
    Ok(changes.filter_map(|entree| Some(entree.get(3..)?.to_vec())).filter(|chemin| marques.contains(chemin)).collect())
}

/// Copie l'index d'un worktree, sa date comprise : git relit un fichier écrit dans la même seconde que l'index, et une
/// copie plus jeune lui ferait croire propre un fichier changé à la même taille. La copie est neuve, jamais écrite à
/// travers un lien posé là d'avance.
fn copier_l_index(index: &Path, copie: &Path) -> io::Result<()> {
    let _ = fs::remove_file(copie);
    let (mut lu, mut pose) = (fs::File::open(index)?, fs::File::create_new(copie)?);
    io::copy(&mut lu, &mut pose)?;
    pose.set_modified(lu.metadata()?.modified()?)
}

/// Le chemin canonique d'un chemin qui n'existe peut-être pas : son plus proche ancêtre qui existe, canonisé, puis le
/// reste tel quel. Le chemin ne porte pas `..`.
fn canonique(chemin: &Path) -> io::Result<PathBuf> {
    let mut reste = Vec::new();
    for ancetre in chemin.ancestors() {
        match fs::canonicalize(ancetre) {
            Ok(canon) => return Ok(reste.iter().rev().fold(canon, |canon, nom| canon.join(nom))),
            Err(e) if e.kind() == io::ErrorKind::NotFound => reste.extend(ancetre.file_name()),
            Err(e) => return Err(nommee(e, format!("canonical path of {}", ancetre.display()))),
        }
    }
    Err(io::Error::new(io::ErrorKind::NotFound, format!("canonical path of {}: no ancestor exists", chemin.display())))
}

#[cfg(test)]
mod tests;
