//! Comment la forge lance ses commandes : git par `git::geste`, avec en plus `GIT_NO_REPLACE_OBJECTS=1` (ce que Kraken
//! lit est ce qu'il pousse), `GIT_TERMINAL_PROMPT=0` et `GCM_INTERACTIVE=never` ; `gh` ([`programme_gh`]) avec
//! `--repo <h/p/d>`, sauf `gh auth status`, qui n'a pas ce drapeau et prend `--hostname <h>`, lancé dans le dossier de
//! Kraken et jamais dans le dépôt visé, avec `GH_PROMPT_DISABLED=1` et l'environnement de Kraken (ses identifiants).
//! Chaque commande écrit sa sortie et ses erreurs dans deux fichiers du dossier de Kraken, effacés une fois lus, et a
//! son délai ([`DELAI`]) : au-delà, son arbre meurt, et c'est le refus de son étape, sauf un push ou l'ouverture d'une
//! PR, qui se rejoue d'abord ([`Forge::essayer`]).

use std::env;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::branchements::git::{IDENTITE, geste};
use crate::branchements::processus::{attendre, echeance, tuer_et_attendre};
use crate::coeur::cles::forme_de_cle;
use crate::coeur::erreur::{Code, Refus, nommee, queue};
use crate::coeur::fil::{Couleur, lot};
use crate::coeur::json::{self, Json};
use crate::coeur::plan::{Tache, sous_github};
use crate::coeur::texte::en_ligne;

/// La lecture de la CI : un tour tout de suite, puis toutes les 15 s, 30 min au plus.
pub(crate) const ATTENTE_DE_LA_CI: (Duration, Duration) = (Duration::from_secs(15), Duration::from_secs(30 * 60));

/// Le délai de chaque commande de la forge.
// raccourci : un ssh qui attendrait une saisie n'est borné que par ce délai ; monter (BatchMode) si un fetch ou un push
// ssh se montre lent à échouer
pub(crate) const DELAI: Duration = Duration::from_secs(120);

/// Les pauses avant le second et le troisième essai d'un push ou de l'ouverture d'une PR ([`Forge::essayer`]).
const PAUSES: [Duration; 2] = [Duration::from_secs(10), Duration::from_secs(60)];

/// Ce que git, `gh` et la forge écrivent, en minuscules, d'un refus que dix ou soixante secondes ne changent pas : une
/// branche distante qui a avancé (`[rejected]`), une règle ou un crochet de la forge, un droit qui manque, une demande
/// qu'elle ne prend pas (404, 422, un corps trop long). Les trois derniers (une clé de déploiement en lecture
/// seule, un dépôt absent ou fermé, dit à git puis à `gh`) sont ce qu'on sait de GitHub : aucun n'a été lu dans une
/// vraie sortie.
// raccourci : une liste de mots, car git sort en 128 pour un réseau coupé comme pour un droit qui manque, et `gh` en 1
// pour les deux ; un refus qu'elle ne nomme pas se rejoue deux fois pour rien (70 s) ; monter : y ajouter ses mots
// quand il se montre
const SANS_ESPOIR: [&str; 18] = [
    "[rejected]",
    "declined",
    "refusing to allow",
    "permission denied",
    "permission to",
    "authentication failed",
    "could not read username",
    "error: 403",
    "http 401",
    "http 403",
    "http 404",
    "http 422",
    "not accessible",
    "must be a collaborator",
    "is too long",
    "marked as read only",
    "repository not found",
    "could not resolve to a repository",
];

/// Ce que `gh pr view <branche>` écrit d'une branche qui n'a pas de PR : la seule lecture après laquelle un create raté
/// se rejoue.
const AUCUNE_PR: &str = "no pull requests found";

/// Ce que la forge pose sur chacun de ses gestes git, en plus de `git::geste` : git lit les objets tels qu'ils sont,
/// sans les remplacements que le dépôt déclare, et ne demande rien à personne.
pub(crate) const GIT_FORGE: [(&str, &str); 3] =
    [("GIT_NO_REPLACE_OBJECTS", "1"), ("GIT_TERMINAL_PROMPT", "0"), ("GCM_INTERACTIVE", "never")];

/// L'issue d'un check en échec, en majuscules : la conclusion d'un run, ou l'état d'un statut.
const ECHECS: [&str; 6] = ["FAILURE", "CANCELLED", "TIMED_OUT", "ACTION_REQUIRED", "STARTUP_FAILURE", "ERROR"];

/// Les runs que `gh run list --limit` rend d'un commit au plus, et les statuts que l'api en rend sur une page
/// (`per_page`) : 100. Une liste de cette taille est peut-être coupée, et un vert ne se prouve pas sur elle.
const COUPEE: usize = 100;

/// Les champs d'un run que `gh run list --json` rend, et que la CI lit.
pub(crate) const CHAMPS_DES_RUNS: &str =
    "workflowName,name,status,conclusion,startedAt,createdAt,updatedAt,event,workflowDatabaseId,databaseId";

/// La correction du refus 8005.
const PUBLIER: &str =
    "Nothing is pushed, and the wave branch stays local: review it, then push it and open its PR yourself.";

/// La correction du refus 8005 pour une clé.
const CLE: &str = "Nothing is pushed, and the wave branch stays local. If the key is real, take it out of every \
                   commit of the branch and look at where the hand read it; if it is a fake one (a test, an \
                   example), build it at run time. Then push the branch and open its PR yourself.";

/// La correction du refus 8009.
const REINTEGRER: &str = "The PR stays open, and Lydite does not retry its CI: merge the base back into the PR \
                          branch, then retry it yourself.";

/// La correction du refus 8010.
const CHANGEE: &str = "Lydite stops and no longer touches the PR: look at who closed, merged or pushed to it.";

/// Le programme `gh` de la forge : celui que nomme `LYDITE_GH`, sinon `gh`. Le seul endroit où Kraken lit `LYDITE_GH`.
pub(crate) fn programme_gh() -> OsString {
    env::var_os("LYDITE_GH").unwrap_or_else(|| "gh".into())
}

/// Le distant `origin` du dépôt visé, lu une fois, avant la vague : Kraken s'en sert pour toute la suite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Distant {
    /// L'URL que le dépôt écrit pour `origin`, où git va chercher et pousse : ses `insteadOf` s'y appliquent, comme à
    /// `origin`.
    pub(crate) url: String,
    /// L'hôte, que `gh auth status --hostname` prend.
    pub(crate) hote: String,
    /// `<hôte>/<propriétaire>/<dépôt>`, que `gh --repo` prend.
    pub(crate) depot: String,
}

/// Le distant `origin` du dépôt visé (8001) : la première URL que le dépôt écrit pour lui (`git config --get-all
/// remote.origin.url`), lue en hôte, propriétaire et dépôt par [`analyser`]. `git remote get-url` rendrait l'URL après
/// ses `insteadOf` : un distant que l'humain ne nomme pas, local dans les essais.
pub(crate) fn distant(dossier: &Path, depot: &Path) -> Result<Distant, Refus> {
    let refus = |preuve: String| {
        Refus::new(
            Code::DistantIllisible,
            preuve,
            "Give the target repository an origin remote that names its forge (git remote add origin \
             https://<host>/<owner>/<repository>), or run the wave without --pr.",
        )
    };
    let lue = jouer(git_forge(depot, &["config", "--get-all", "remote.origin.url"]), dossier, None, DELAI)
        .and_then(Rendu::reussi)
        .map_err(|vu| refus(format!("the repository {} has no origin remote: {vu}", depot.display())))?;
    let url = lue.lines().next().unwrap_or_default().trim();
    analyser(url).ok_or_else(|| {
        // Une URL https qui porte des identifiants ne se recopie pas dans la preuve, que stderr reçoit.
        let identifiants =
            url.strip_prefix("https://").is_some_and(|reste| reste.split('/').next().is_some_and(|a| a.contains('@')));
        let vue = if identifiants { "an https URL that carries credentials".to_string() } else { format!("\"{url}\"") };
        refus(format!(
            "the origin URL, {vue}, does not name a host, an owner and a repository: Lydite reads https://h/p/d, \
             ssh://[u@]h[:port]/p/d and [u@]h:p/d, each with or without .git"
        ))
    })
}

/// L'hôte, le propriétaire et le dépôt d'une URL de distant, dans l'une de ses trois formes : `https://h/p/d`,
/// `ssh://[u@]h[:port]/p/d` et `[u@]h:p/d` (celle de scp), chacune avec ou sans `.git`. `None` pour une URL locale (un
/// chemin, `file://`, une lettre de lecteur), un autre schéma, des identifiants dans une URL https, un hôte ou un
/// utilisateur qui n'est pas un nom simple (une option de ssh en serait une), ou un chemin qui n'a pas deux noms.
fn analyser(url: &str) -> Option<Distant> {
    let (hote, chemin) = if let Some(reste) = url.strip_prefix("https://") {
        reste.split_once('/')?
    } else if let Some(reste) = url.strip_prefix("ssh://") {
        let (autorite, chemin) = reste.split_once('/')?;
        let hote = sans_utilisateur(autorite)?;
        let hote = match hote.split_once(':') {
            Some((hote, port)) if !port.is_empty() && port.bytes().all(|c| c.is_ascii_digit()) => hote,
            Some(_) => return None,
            None => hote,
        };
        (hote, chemin)
    } else if !url.contains("://") {
        // La forme de scp : un `/` avant le premier `:` en fait un chemin du poste, pour git comme pour Kraken.
        let (avant, chemin) = url.split_once(':')?;
        if avant.contains('/') {
            return None;
        }
        (sans_utilisateur(avant)?, chemin)
    } else {
        return None;
    };
    let (proprietaire, nom) = chemin.strip_suffix(".git").unwrap_or(chemin).split_once('/')?;
    // Une lettre seule est un lecteur sous Windows : `C:depot/x` est un chemin du poste.
    let hote_lu = hote.len() > 1
        && !hote.starts_with(['-', '.'])
        && hote.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-'));
    let depot = format!("{hote}/{proprietaire}/{nom}");
    (hote_lu && nom_lu(proprietaire) && nom_lu(nom)).then(|| Distant { url: url.into(), hote: hote.into(), depot })
}

/// L'hôte d'une autorité `[u@]h`, dont l'utilisateur, s'il y en a un, est un nom simple : un mot de passe ne s'y écrit
/// pas.
fn sans_utilisateur(autorite: &str) -> Option<&str> {
    match autorite.split_once('@') {
        Some((utilisateur, hote)) => nom_lu(utilisateur).then_some(hote),
        None => Some(autorite),
    }
}

/// Un nom simple, de propriétaire, de dépôt ou d'utilisateur : des lettres et des chiffres ASCII, `.`, `-` et `_`, ni
/// `.` ni `..`, et pas d'abord un `-`.
fn nom_lu(nom: &str) -> bool {
    !nom.is_empty()
        && nom != "."
        && nom != ".."
        && !nom.starts_with('-')
        && nom.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_'))
}

/// Un geste git de la forge dans `dir` : `git::geste`, et les variables de [`GIT_FORGE`].
fn git_forge(dir: &Path, args: &[&str]) -> Command {
    let mut git = geste(dir, args);
    git.envs(GIT_FORGE);
    git
}

/// Ce qu'une commande de la forge a rendu, lu dans ses fichiers : la commande dite pour une preuve, son statut, sa
/// sortie et ses erreurs.
#[derive(Debug)]
struct Rendu {
    quoi: String,
    statut: ExitStatus,
    sortie: String,
    erreurs: String,
}

impl Rendu {
    fn reussi(self) -> Result<String, String> {
        if self.statut.success() {
            return Ok(self.sortie);
        }
        let dit = format!("{}{}", self.erreurs, self.sortie);
        Err(format!("{} failed ({}): {}", self.quoi, self.statut, queue(dit.trim())))
    }

    /// Comme [`Self::reussi`], sauf qu'un échec ne porte que ses erreurs, jamais sa sortie : seulement combien d'octets
    /// elle compte.
    fn reussi_sans_sortie(self) -> Result<String, String> {
        if self.statut.success() {
            return Ok(self.sortie);
        }
        let mut dit = format!("{} failed ({}): {}", self.quoi, self.statut, queue(self.erreurs.trim()));
        if !self.sortie.is_empty() {
            dit.push_str(&format!("; {} bytes on the standard output, not shown", self.sortie.len()));
        }
        Err(dit)
    }
}

/// Joue la commande sous `delai`, comme `executer` (srt.rs) joue une preuve : son entrée lue dans le fichier
/// `entree` (rien sans lui), sa sortie et ses erreurs écrites dans deux fichiers du dossier de Kraken, effacés une fois
/// lus. Kraken n'attend que l'enfant : un petit-enfant qui garde ces fichiers ouverts ne retient rien. Au-delà du
/// délai, son arbre entier meurt. Err dit, en commençant par la commande, pourquoi elle n'a rien rendu : elle n'a pas
/// pu partir, ou elle a dépassé son délai.
fn jouer(commande: Command, dossier: &Path, entree: Option<&Path>, delai: Duration) -> Result<Rendu, String> {
    let Brut { quoi, statut, sortie, erreurs } = jouer_borne(commande, dossier, entree, delai, u64::MAX)?;
    Ok(Rendu { quoi, statut, sortie: String::from_utf8_lossy(&sortie).into_owned(), erreurs })
}

/// Une commande de la forge qui a raté : ce qui a été vu, et si un autre essai peut passer.
struct Rate {
    vu: String,
    passager: bool,
}

/// Ce que [`jouer_borne`] rend : la sortie en octets, telle qu'elle est lue, au plus `borne` + 1.
struct Brut {
    quoi: String,
    statut: ExitStatus,
    sortie: Vec<u8>,
    erreurs: String,
}

/// [`jouer`], dont la sortie se lit en octets, `borne` + 1 au plus : une sortie plus longue que `borne` en a donc plus
/// que `borne`, et le reste n'est jamais lu. Les erreurs se lisent bornées de même.
fn jouer_borne(
    mut commande: Command,
    dossier: &Path,
    entree: Option<&Path>,
    delai: Duration,
    borne: u64,
) -> Result<Brut, String> {
    let quoi = decrire(&commande);
    let fichiers = dossier.join(format!("forge-{}", lot()));
    let (sortie, erreurs) = (fichiers.with_extension("sortie"), fichiers.with_extension("erreurs"));
    let issue = match partir(&mut commande, dossier, entree, (&sortie, &erreurs)) {
        Err(e) => Err(format!("cannot start {quoi}: {e}")),
        Ok(mut enfant) => match attendre(&mut enfant, echeance(delai)) {
            Ok(Some(statut)) => Ok(statut),
            Ok(None) => {
                let mise_a_mort =
                    tuer_et_attendre(&mut enfant).err().map_or_else(String::new, |e| format!("; kill: {e}"));
                Err(format!("{quoi}: timed out ({} s){mise_a_mort}", delai.as_secs_f32()))
            }
            Err(e) => Err(format!("{quoi}: cannot wait for it: {e}")),
        },
    };
    let lire = |chemin: &Path| {
        let mut octets = Vec::new();
        let lu = File::open(chemin).and_then(|f| f.take(borne.saturating_add(1)).read_to_end(&mut octets));
        let _ = fs::remove_file(chemin);
        lu.map(|_| octets).map_err(|e| format!("{quoi}: {} unreadable: {e}", chemin.display()))
    };
    let (lue, dite) = (lire(&sortie), lire(&erreurs));
    let statut = issue?;
    let erreurs = String::from_utf8_lossy(&dite?).into_owned();
    Ok(Brut { statut, sortie: lue?, erreurs, quoi })
}

/// Lance la commande, son entrée lue dans `entree` (rien sans lui), sa sortie et ses erreurs écrites dans ces deux
/// fichiers, que le dossier de Kraken, créé s'il manque, reçoit.
fn partir(
    commande: &mut Command,
    dossier: &Path,
    entree: Option<&Path>,
    (sortie, erreurs): (&Path, &Path),
) -> io::Result<Child> {
    fs::create_dir_all(dossier).map_err(|e| nommee(e, format!("state folder {}", dossier.display())))?;
    let entree = match entree {
        Some(chemin) => Stdio::from(File::open(chemin).map_err(|e| nommee(e, chemin.display()))?),
        None => Stdio::null(),
    };
    let creer = |chemin: &Path| File::create(chemin).map_err(|e| nommee(e, chemin.display()));
    commande.stdin(entree).stdout(creer(sortie)?).stderr(creer(erreurs)?).spawn()
}

/// La commande, pour une preuve : son programme et ses arguments, sans les réglages `-c` que porte un geste git en
/// tête, puis son dossier.
fn decrire(commande: &Command) -> String {
    let mut args = commande.get_args().map(OsStr::to_string_lossy).peekable();
    while args.peek().is_some_and(|arg| arg == "-c") {
        args.next();
        args.next();
    }
    let mots: Vec<_> = std::iter::once(commande.get_program().to_string_lossy()).chain(args).collect();
    let dans = commande.get_current_dir().map_or_else(String::new, |dir| format!(" in {}", dir.display()));
    format!("{}{dans}", mots.join(" "))
}

/// Un sha de commit complet, tel que le fil l'écrit : 40 hexadécimaux minuscules.
fn est_sha(texte: &str) -> bool {
    texte.len() == 40 && texte.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

/// La branche de la vague a de quoi pousser (8004) : `tete`, la tête que rend l'assemblage, n'est plus `base`. Seul
/// Kraken avance cette branche, par des fusions : si elle a quitté sa base, elle a au moins un commit de plus.
pub(crate) fn a_pousser(base: &str, tete: &str) -> Result<(), Refus> {
    if tete != base {
        return Ok(());
    }
    Err(Refus::new(
        Code::RienAPousser,
        format!("the wave branch stayed on its base {base}: no task is assembled in it"),
        "Nothing is pushed or opened: retry the tasks in a new wave.",
    ))
}

/// Ce que le titre et le corps d'une issue pèsent ensemble au plus, en octets d'UTF-8 (8013).
const POIDS_D_UNE_ISSUE: usize = 65_536;

/// Ce que Kraken lit au plus de la sortie de `gh issue view` : le titre et le corps au plus long qu'ils puissent
/// s'écrire en JSON (un caractère en vaut au plus six, `<`), et la place du reste de l'objet.
const SORTIE_D_UNE_ISSUE: u64 = 6 * POIDS_D_UNE_ISSUE as u64 + 4096;

/// Une issue ouverte du distant, lue par [`lire_issue`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Issue {
    pub(crate) numero: u64,
    pub(crate) titre: String,
    pub(crate) corps: String,
}

/// L'issue `numero` du distant `origin` du dépôt visé : le distant se lit ([`distant`], 8001), puis `gh issue view
/// <numero> --json number,state,title,body,url --repo <hôte>/<propriétaire>/<dépôt>` se joue comme tout appel de la
/// forge à `gh` ([`Forge::gh`] : dans le dossier de Kraken, sous [`DELAI`], `GH_PROMPT_DISABLED=1`). Sa sortie se lit
/// bornée ([`SORTIE_D_UNE_ISSUE`]) et se pèse avant tout usage : plus longue que la borne, pas de l'UTF-8, ou un titre
/// et un corps de plus de [`POIDS_D_UNE_ISSUE`] octets, c'est 8013. `gh` en échec, un JSON faux, un champ qui manque,
/// un autre numéro, une PR (son `url` porte `/pull/`) ou un état autre que `OPEN`, c'est 8012. La sortie de `gh` porte
/// le titre et le corps, écrits par un autre : ni le JSON faux ni le champ qui manque ne la recopient, et ne disent que
/// ce que Kraken en a mesuré.
pub(crate) fn lire_issue(gh: &OsStr, dossier: &Path, depot: &Path, numero: u64) -> Result<Issue, Refus> {
    let distant = distant(dossier, depot)?;
    let illisible = |preuve: String| {
        Refus::new(
            Code::IssueIllisible,
            preuve,
            format!(
                "Name with --issue an open issue of {} (gh issue view {numero} --repo {}), connect gh to its host, \
                 then retry.",
                distant.url, distant.depot
            ),
        )
    };
    let trop_longue = |preuve: String| {
        Refus::new(
            Code::IssueTropLongue,
            preuve,
            "Shorten the issue's title and body (64 KiB of UTF-8 at most), or write a plan, then retry.",
        )
    };
    let n = numero.to_string();
    let forge = Forge { gh, dossier, depot, distant: distant.clone(), pause: &thread::sleep };
    let vue = forge.gh(&["issue", "view", &n, "--json", "number,state,title,body,url"]);
    let Brut { quoi, statut, sortie, erreurs } =
        jouer_borne(vue, dossier, None, DELAI, SORTIE_D_UNE_ISSUE).map_err(illisible)?;
    if !statut.success() {
        // Ses erreurs seules : sa sortie peut porter le titre et le corps.
        return Err(illisible(format!("{quoi} failed ({statut}): {}", queue(erreurs.trim()))));
    }
    if sortie.len() as u64 > SORTIE_D_UNE_ISSUE {
        return Err(trop_longue(format!(
            "gh returns issue {numero} in more than {SORTIE_D_UNE_ISSUE} bytes: its title and body exceed \
             {POIDS_D_UNE_ISSUE} bytes"
        )));
    }
    let Ok(json) = std::str::from_utf8(&sortie) else {
        return Err(trop_longue(format!("gh does not return issue {numero} in UTF-8")));
    };
    let Ok(Json::Objet(lue)) = json::document(json) else {
        return Err(illisible(format!("gh does not return issue {numero} as a JSON object ({} bytes)", sortie.len())));
    };
    let texte = |cle: &str| match lue.get(cle) {
        Some(Json::Texte(texte)) => Some(texte.as_str()),
        _ => None,
    };
    let lu = match lue.get("number") {
        Some(Json::Nombre(nombre)) => nombre.parse::<u64>().ok(),
        _ => None,
    };
    let (etat, titre, corps, url) = (texte("state"), texte("title"), texte("body"), texte("url"));
    let (Some(lu), Some(etat), Some(titre), Some(corps), Some(url)) = (lu, etat, titre, corps, url) else {
        let lus = [("number", lu.is_some()), ("state", etat.is_some()), ("title", titre.is_some())];
        let lus = lus.into_iter().chain([("body", corps.is_some()), ("url", url.is_some())]);
        let manquants: Vec<&str> = lus.filter(|(_, lu)| !lu).map(|(cle, _)| cle).collect();
        return Err(illisible(format!(
            "gh does not return, of issue {numero}, these fields with their type: {}",
            manquants.join(", ")
        )));
    };
    if lu != numero {
        return Err(illisible(format!("gh returns issue {lu}, not issue {numero}")));
    }
    if url.contains("/pull/") {
        return Err(illisible(format!("number {numero} is that of a PR, not of an issue: its url carries /pull/")));
    }
    if etat != "OPEN" {
        return Err(illisible(format!("issue {numero} is not open: its state is {etat}")));
    }
    let poids = titre.len() + corps.len();
    if poids > POIDS_D_UNE_ISSUE {
        return Err(trop_longue(format!(
            "the title and body of issue {numero} weigh {poids} bytes, more than {POIDS_D_UNE_ISSUE}"
        )));
    }
    Ok(Issue { numero, titre: titre.into(), corps: corps.into() })
}

/// Ce dont chaque geste de la forge a besoin, une fois le distant lu ([`distant`]).
pub(crate) struct Forge<'a> {
    /// Le programme `gh` : [`programme_gh`], ou un faux dans les essais.
    pub(crate) gh: &'a OsStr,
    /// Le dossier de Kraken : `gh` y part, et chaque commande y écrit sa sortie.
    pub(crate) dossier: &'a Path,
    /// Le dépôt visé, où joue git.
    pub(crate) depot: &'a Path,
    pub(crate) distant: Distant,
    /// L'attente entre deux essais ([`PAUSES`]) : `thread::sleep`, ou ce que les essais mettent à sa place.
    pub(crate) pause: &'a dyn Fn(Duration),
}

/// Une PR ouverte, telle que `gh` la relit : son numéro et son adresse.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct PrOuverte {
    pub(crate) numero: u64,
    pub(crate) url: String,
}

/// La CI d'une PR, lue : sa couleur, et une ligne par check, `<nom> : <issue>`.
#[derive(Debug, PartialEq)]
pub(crate) struct Ci {
    pub(crate) couleur: Couleur,
    pub(crate) texte: String,
}

/// Ce qu'un tour de lecture de la CI a vu.
enum Tour {
    Verdict(Ci),
    /// Un vert dont la liste ne porte aucun run d'Actions, ou que des runs sautés : il ne se croit qu'au second tour de
    /// suite.
    SansRun(Ci),
    /// Pas encore de verdict : des checks en cours ou sans succès, aucun check, ou une lecture ratée, dit en clair.
    Attente(String),
    /// La PR a changé (8010) ou est en conflit (8009) : Kraken s'arrête.
    Arret(Refus),
}

impl Forge<'_> {
    /// Joue la commande sous [`DELAI`] : sa sortie si elle réussit, sinon ce qui a été vu.
    pub(crate) fn faire(&self, commande: Command, entree: Option<&Path>) -> Result<String, String> {
        jouer(commande, self.dossier, entree, DELAI).and_then(Rendu::reussi)
    }

    /// [`Forge::faire`], dont l'échec dit de plus si un autre essai peut passer : la commande n'a pas rendu dans son
    /// délai, ou rien de ce qu'elle a écrit n'est dans [`SANS_ESPOIR`]. Une limite de débit passe, que GitHub rend
    /// aussi en 403. Seul se juge ce que la commande a écrit : sa ligne porte un titre, qui peut citer « HTTP 403 ».
    fn essayer(&self, commande: Command, entree: Option<&Path>) -> Result<String, Rate> {
        let rendu = jouer(commande, self.dossier, entree, DELAI).map_err(|vu| Rate { vu, passager: true })?;
        let dit = format!("{}{}", rendu.erreurs, rendu.sortie).to_lowercase();
        let passager = dit.contains("rate limit") || !SANS_ESPOIR.iter().any(|mot| dit.contains(mot));
        rendu.reussi().map_err(|vu| Rate { vu, passager })
    }

    /// Dit sur stderr ce qui a raté, puis attend `pause` avant l'essai suivant.
    fn patienter(&self, pause: Duration, vu: &str) {
        eprintln!("next try in {} s: {vu}", pause.as_secs());
        (self.pause)(pause);
    }

    pub(crate) fn git(&self, args: &[&str]) -> Command {
        git_forge(self.depot, args)
    }

    /// `gh`, sans argument : lancé dans le dossier de Kraken, jamais dans le dépôt visé, sans rien demander à personne,
    /// avec l'environnement de Kraken.
    fn gh_seul(&self) -> Command {
        let mut gh = Command::new(self.gh);
        gh.current_dir(self.dossier).env("GH_PROMPT_DISABLED", "1");
        gh
    }

    /// `gh <args> --repo <h/p/d>` : un appel qui vise le dépôt le nomme, et ne le tire jamais d'un dossier.
    fn gh(&self, args: &[&str]) -> Command {
        let mut gh = self.gh_seul();
        gh.args(args).args(["--repo", &self.distant.depot]);
        gh
    }

    /// La base que nomme `--pr` (8002) : `git check-ref-format --branch` la prend telle quelle, puis la tête de
    /// `refs/heads/<branche>` du distant se lit ([`Forge::tete_distante`]). Rend son sha, d'où part la vague : les
    /// commits locaux non poussés n'y sont pas.
    pub(crate) fn base_distante(&self, branche: &str) -> Result<String, Refus> {
        let refus = |preuve: String| {
            let correction = format!(
                "Give --pr a branch that exists on the remote {} (git ls-remote --heads {}), then retry.",
                self.distant.url, self.distant.url
            );
            Refus::new(Code::BaseInconnue, preuve, correction)
        };
        let lue = self.faire(self.git(&["check-ref-format", "--branch", branche]), None).map_err(refus)?;
        if lue.trim_end() != branche {
            let lue = lue.trim_end();
            return Err(refus(format!(
                "\"{branche}\" is not a branch that git takes as it is: it reads \"{lue}\" there"
            )));
        }
        self.tete_distante(branche).map_err(refus)
    }

    /// La tête de `refs/heads/<branche>` du distant, lue dans une ref à Kraken et non dans `FETCH_HEAD`, que le fetch
    /// automatique d'un éditeur peut réécrire entre le fetch de Kraken et sa lecture : `git fetch --no-tags
    /// --no-write-fetch-head <url> refs/heads/<branche>:refs/lydite/base/<lot>` la pose, `rev-parse` la lit, et
    /// `update-ref -d` la retire, quoi qu'ait rendu la lecture. Le `<lot>` est celui de la commande ([`lot`]), que
    /// personne d'autre ne tire : deux vagues à `--pr` d'un même dépôt ne se disputent rien. `--no-tags` : un fetch qui
    /// range dans une ref rapporte aussi les étiquettes de l'histoire ramenée, que Kraken n'a pas à poser dans le dépôt
    /// visé. `--no-write-fetch-head` : Kraken n'écrit ni ne lit `FETCH_HEAD`, celui de l'humain reste tel qu'il est.
    /// Une ref qui ne se retire pas se dit sur stderr, et reste.
    // raccourci : un Kraken tué entre le fetch et le retrait laisse sa ref refs/lydite/base/… dans le dépôt visé ;
    // monter vers un ménage de ces refs au lancement si elles s'accumulent
    fn tete_distante(&self, branche: &str) -> Result<String, String> {
        self.tete_distante_avec(branche, || {})
    }

    /// [`Forge::tete_distante`], où `entre` joue entre le fetch et la lecture : la fenêtre où le fetch automatique d'un
    /// éditeur réécrit `FETCH_HEAD`, que les essais remplissent.
    fn tete_distante_avec(&self, branche: &str, entre: impl FnOnce()) -> Result<String, String> {
        let ici = format!("refs/lydite/base/{}", lot());
        let ramene = format!("refs/heads/{branche}:{ici}");
        self.faire(self.git(&["fetch", "--no-tags", "--no-write-fetch-head", &self.distant.url, &ramene]), None)?;
        entre();
        let lue = self.faire(self.git(&["rev-parse", "--verify", &format!("{ici}^{{commit}}")]), None);
        if let Err(vu) = self.faire(self.git(&["update-ref", "-d", &ici]), None) {
            eprintln!("the ref {ici} cannot be removed, it stays in the target repository: {vu}");
        }
        Ok(lue?.trim().to_string())
    }

    /// `gh` se lance et se dit connecté à l'hôte du distant (8003) : `gh auth status --hostname <h>`, sans `--repo`,
    /// que cette commande n'a pas.
    pub(crate) fn connecte(&self) -> Result<(), Refus> {
        let mut gh = self.gh_seul();
        gh.args(["auth", "status", "--hostname", &self.distant.hote]);
        self.faire(gh, None).map(drop).map_err(|vu| {
            let hote = &self.distant.hote;
            let correction = format!(
                "Install gh and connect it to {hote} (gh auth login --hostname {hote}), or name with LYDITE_GH the gh \
                 program to run, then retry."
            );
            Refus::new(Code::GhInjoignable, vu, correction)
        })
    }

    /// Rien de ce que Kraken publierait ne revient à l'humain (8005) : aucun fichier de `.github/`, à la racine et en
    /// toute casse, ne change entre `base` et `tete` ; aucun commit de `base..tete` n'a pour auteur ou pour committer
    /// un autre que Kraken ([`commit_etranger`]) ; et aucun des `chemins` du poste (le dossier personnel, le dossier de
    /// Kraken, le dépôt visé), écrit avec `\` et avec `/`, sans casse sous Windows, ne paraît dans une ligne ajoutée du
    /// diff (`git diff -U0 --text --no-ext-diff`), dans le message d'un commit poussé (`base..tete`), dans le titre ou
    /// dans le corps. Les deux `git diff` fixent `--no-relative`, `--submodule=short` et `--src-prefix=a/
    /// --dst-prefix=b/` : le dépôt visé peut être un sous-dossier du dépôt, et la configuration de l'humain ou du
    /// dépôt (`diff.relative`, `diff.submodule`, `diff.noprefix`, `diff.dstPrefix`) ne change ni ce qu'ils disent ni
    /// la forme de leurs noms. Elle lit aussi l'historique de la plage, commit par commit (`git log -p -m -U0`, mêmes
    /// drapeaux ; celui des noms, `git log --name-only`, fixe aussi `--no-relative`) : les noms des fichiers que
    /// chaque commit change rejoignent ceux du diff net dans la recherche des mots, et les lignes ajoutées de
    /// chaque commit (« les lignes ajoutées de <fichier> dans l'historique poussé ») se cherchent après celles du
    /// diff net, si bien qu'un contenu ajouté puis retiré ne passe pas.
    /// Un chemin sans nom, une racine, ne compte pas : il paraîtrait partout.
    // raccourci : un chemin écrit autrement (échappé en `\\`, en nom court 8.3, sous `~`) passe ; monter si une PR en
    // montre un
    ///
    /// Un git qui échoue y donne son erreur, jamais sa sortie : elle peut porter des lignes d'un diff, donc une clé.
    /// Un nom de fichier qui a la forme d'une clé n'est jamais écrit dans une preuve (voir [`nom_a_ecrire`]) : ni dans
    /// le refus de `.github/`, ni dans les lieux des lignes ajoutées, ni dans le refus de la clé.
    ///
    /// La garde de l'utilisateur s'y ajoute : le fichier `garde` du dossier de Kraken, un mot ou une suite de mots par
    /// ligne (une ligne vide ou commentée par `#` ne compte pas, les blancs des bords non plus), facultatif. Chaque
    /// mot, sans casse (caractère par caractère) et comme sous-chaîne, se cherche d'abord dans les noms des fichiers
    /// changés, avant tout autre refus, puis dans les mêmes lieux que les chemins et dans le nom de la `branche`
    /// poussée. Un mot trouvé est le refus 8005, dont la preuve dit « la ligne <n> de la garde paraît dans <lieu> » :
    /// ni le mot, ni le chemin de la garde. Aucune partie variable du refus ne porte un mot de la garde, sauf un sha :
    /// fait d'hexadécimaux, il n'y est pas confronté, si bien qu'un mot court des lettres a à f (« cafe ») peut s'y
    /// lire par hasard ; et un mot court peut se lire dans le texte fixe, comme « dan » dans « dans ». Un fichier qui
    /// ne se lit pas est le refus 6006, qui garde son chemin, avant toute lecture du diff.
    ///
    /// Une ligne de la garde qui porte au moins deux mots séparés par des blancs se compare aussi sous une forme
    /// repliée, des deux côtés : en minuscules, toute suite de caractères ni lettres ni chiffres réduite à un seul
    /// blanc, sans blanc aux bords. Un nom en deux mots coupé en fin de ligne, ou séparé par un préfixe de commentaire,
    /// est donc trouvé ; un mot seul reste comparé à la lettre.
    // raccourci : ß et la normalisation NFC ne sont pas repliés, et le sigma final se compare comme un sigma ; monter
    // si un cas les montre
    ///
    /// Enfin, une ligne ajoutée qui a la forme d'une clé ([`forme_de_cle`]) est refusée : elle se cherche en dernier,
    /// dans les lignes ajoutées du diff net, puis, s'il n'y a rien, dans celles de chaque commit poussé. La preuve
    /// nomme le fichier, la ligne et la forme, jamais la ligne (`<fichier>, line <n>: an added line has the shape of
    /// a key (<forme>)`, avec `in the pushed history` après le numéro pour l'historique), et ne nomme pas un fichier
    /// dont le nom a lui-même la forme d'une clé, y compris un nom cité par git, dont chaque échappement se lit comme
    /// un blanc. La correction est [`CLE`].
    // raccourci : une ligne que git montre déplacée avec son fichier, sans changement, n'est pas une ligne ajoutée et
    // n'est pas lue (elle est déjà dans la base), monter si une clé arrive par un déplacement
    // raccourci : le titre, le corps, les messages des commits et le nom de la branche ne sont pas lus pour les clés,
    // monter si un texte venu d'une main ou d'une issue y entre
    // raccourci : l'erreur de git n'est pas confrontée aux formes de clés (git n'y écrit pas de ligne du diff), monter
    // si une erreur de git en montre une
    pub(crate) fn publiable(
        &self,
        base: &str,
        tete: &str,
        branche: &str,
        titre: &str,
        corps: &str,
        chemins: &[&Path],
    ) -> Result<(), Refus> {
        let garde = lire_la_garde(self.dossier)?;
        let refus = |preuve: String| Refus::new(Code::PublicationRefusee, preuve, PUBLIER);
        let lire = |args: &[&str]| {
            let vu = |vu: String| match garde.trouve(&Texte::new(&vu)) {
                Some(numero) => {
                    let dit = "what Lydite would publish cannot be read";
                    refus(format!("{dit}: line {numero} of the garde file appears in git's error"))
                }
                None => refus(format!("what Lydite would publish cannot be read: {vu}")),
            };
            jouer(self.git(args), self.dossier, None, DELAI).and_then(Rendu::reussi_sans_sortie).map_err(vu)
        };
        let noms = lire(&["diff", "--name-only", "--no-relative", "-z", "--no-renames", base, tete, "--"])?;
        // Les noms des fichiers changés d'abord, pour tous les mots et avant tout autre refus : un lieu, ou le refus de
        // `.github/`, nomme son fichier, qui ne doit porter aucun mot de la garde.
        let plage = format!("{base}..{tete}");
        let noms_historique = lire(&[
            "log",
            "-m",
            "--name-only",
            "--no-relative",
            "-z",
            "--no-renames",
            "--format=",
            "--no-show-signature",
            &plage,
            "--",
        ])?;
        let noms_bas: Vec<Texte> = noms.split('\0').chain(noms_historique.split('\0')).map(Texte::new).collect();
        for ligne in &garde.lignes {
            let numero = ligne.numero;
            if noms_bas.iter().any(|nom| ligne.dans(nom)) {
                return Err(refus(format!("line {numero} of the garde file appears in the name of a changed file")));
            }
        }
        let github: Vec<&str> = noms
            .split('\0')
            .filter(|nom| {
                let nom = nom.to_ascii_lowercase();
                nom == ".github" || nom.starts_with(".github/")
            })
            .map(nom_a_ecrire)
            .collect();
        if !github.is_empty() {
            return Err(refus(format!("{} changes between the base {base} and the head {tete}", github.join(", "))));
        }
        let diff = lire(&[
            "diff",
            "-U0",
            "--no-relative",
            "--submodule=short",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            "--text",
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            base,
            tete,
            "--",
        ])?;
        let historique = lire(&[
            "log",
            "-p",
            "-m",
            "-U0",
            "--format=",
            "--no-relative",
            "--submodule=short",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            "--text",
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            "--no-show-signature",
            &plage,
            "--",
        ])?;
        let messages = lire(&["log", "--format=%B", "--no-show-signature", &plage, "--"])?;
        let auteurs = lire(&["log", "--format=%H%x00%an <%ae>%x00%cn <%ce>", "--no-show-signature", &plage, "--"])?;
        if let Some((sha, auteur, committer)) = commit_etranger(&auteurs) {
            let porte = |texte: &str| garde.trouve(&Texte::new(texte)).is_some();
            let qui = if porte(&auteur) || porte(&committer) {
                String::new()
            } else {
                format!(": author \"{auteur}\", committer \"{committer}\"")
            };
            let preuve = format!("commit {sha} is not Lydite's{qui}, between the base {base} and the head {tete}");
            return Err(refus(preuve));
        }
        let mut lieux = ajoutees(&diff);
        lieux.extend(
            ajoutees(&historique).into_iter().map(|(lieu, texte)| (format!("{lieu} in the pushed history"), texte)),
        );
        lieux.push(("the messages of the pushed commits".into(), messages));
        lieux.push(("the title".into(), titre.into()));
        lieux.push(("the body".into(), corps.into()));
        lieux.push(("the name of the branch".into(), branche.into()));
        if let Some(preuve) = garde.dans_les_lieux(&lieux, chemins) {
            return Err(refus(preuve));
        }
        for (texte, dans) in [(diff.as_str(), ""), (historique.as_str(), " in the pushed history")] {
            if let Some((nom, numero, forme)) = premiere_cle_ajoutee(texte) {
                let nom = nom_a_ecrire(nom);
                let preuve = format!("{nom}, line {numero}{dans}: an added line has the shape of a key ({forme})");
                return Err(Refus::new(Code::PublicationRefusee, preuve, CLE));
            }
        }
        Ok(())
    }

    /// Ce que la PR reprendrait du plan ne revient pas à l'humain (8005), jugé avant tout bac : d'abord les `lieux`
    /// (chacun son nom et son texte : l'objectif, la preuve, la mise en forme, l'id et la première ligne de l'objectif
    /// d'une tâche, que `publication::textes_du_plan` dit) par la lecture même de [`Forge::publiable`] : une ligne
    /// de la garde, puis un des `chemins` du poste. Puis les `fichiers` des `taches` : une entrée sous `.github/`
    /// (`sous_github`, en toute casse) est refusée, la tâche nommée par son id, que les `lieux` ont déjà jugé :
    /// l'entrée se cite sauf si une ligne de la garde y paraît, que le refus dit alors sans la citer. Les lieux se
    /// jugent donc avant les `fichiers`, et un refus de lieu nomme sa tâche par son rang, jamais par son id.
    /// `decoupe` : le plan est celui d'un découpeur, que la personne n'a pas écrit, et la correction dit ce qu'elle a
    /// donné (`--split`). Aucune tâche n'est lancée, ni rien poussé (après `--split`, le découpeur a tourné) : la
    /// correction le dit, et que sans `--pr` le plan peut partir ; pour une entrée sous `.github/`, elle dit que Lydite
    /// ne publie rien dessous, et que sans `--pr` elle peut partir.
    pub(crate) fn plan_publiable(
        &self,
        lieux: &[(String, String)],
        taches: &[Tache],
        chemins: &[&Path],
        decoupe: bool,
    ) -> Result<(), Refus> {
        let garde = lire_la_garde(self.dossier)?;
        let donne = "what you gave (with --split the objective, the issue or the proof)";
        let (texte, github) = if decoupe {
            let texte = format!(
                "Change {donne} so that the plan quotes no path of the workstation and no word of the garde file"
            );
            (texte, format!("Change {donne} so that the splitter keeps clear of `.github/`"))
        } else {
            let texte = "Change that text of the plan so that it quotes no path of the workstation and no word of \
                         the garde file";
            (texte.to_string(), "Take the path out of the `fichiers` of the task".to_string())
        };
        let fin = "or run it without --pr: the PR would publish it, and without --pr it can go.";
        if let Some(preuve) = garde.dans_les_lieux(lieux, chemins) {
            let correction = format!("No task has started. {texte}, {fin}");
            return Err(Refus::new(Code::PublicationRefusee, preuve, correction));
        }
        for tache in taches {
            let id = &tache.id;
            let Some(entree) = tache.fichiers.iter().flatten().find(|entree| sous_github(entree)) else { continue };
            let preuve = match garde.trouve(&Texte::new(entree)) {
                Some(numero) => {
                    let ou = format!("an entry of the `fichiers` of task {id}, which is under `.github/`");
                    format!("line {numero} of the garde file appears in {ou}")
                }
                None => {
                    let nom = en_ligne(entree);
                    format!("the `fichiers` of task {id} list {}, which is under `.github/`", nom_a_ecrire(&nom))
                }
            };
            let correction = format!(
                "No task has started. {github}, or run it without --pr: Lydite publishes nothing under `.github/`, and \
                 without --pr it can go."
            );
            return Err(Refus::new(Code::PublicationRefusee, preuve, correction));
        }
        Ok(())
    }

    /// Pousse `tete`, un sha et jamais un nom, dans `refs/heads/<branche>` du distant (8006) : `git -c
    /// push.gpgSign=false push --no-follow-tags --recurse-submodules=no <url> <tete>:refs/heads/<branche>`, sans
    /// forcer. Un commit étranger sur la branche distante fait refuser le push, et le distant ne bouge pas ; la tête
    /// d'une relance, qui descend de la précédente, avance la branche. Un échec qui peut passer ([`Forge::essayer`])
    /// se rejoue deux fois, après chacune des [`PAUSES`] : pousser deux fois le même sha ne change rien. git y parle
    /// anglais (`LC_ALL=C`), pour que ses mots se lisent.
    pub(crate) fn pousser(&self, tete: &str, branche: &str) -> Result<(), Refus> {
        let cible = format!("{tete}:refs/heads/{branche}");
        let refus = |preuve: String| {
            let correction = format!(
                "Look at why the push failed (the network, a branch of the same name, permissions), then push \
                 {branche} yourself: `git push origin {cible}`. If the branch has no PR, open one."
            );
            Refus::new(Code::PousseeRefusee, preuve, correction)
        };
        if !est_sha(tete) {
            return Err(refus(format!("\"{tete}\" is not a sha of 40 hexadecimals: Lydite only pushes a commit")));
        }
        let mut pauses = PAUSES.into_iter();
        loop {
            let mut push = self.git(&[
                "-c",
                "push.gpgSign=false",
                "push",
                "--no-follow-tags",
                "--recurse-submodules=no",
                &self.distant.url,
                &cible,
            ]);
            push.env("LC_ALL", "C");
            let Err(rate) = self.essayer(push, None) else { return Ok(()) };
            match pauses.next() {
                Some(pause) if rate.passager => self.patienter(pause, &rate.vu),
                _ => return Err(refus(rate.vu)),
            }
        }
    }

    /// Ouvre la PR de `branche` contre `base` (8007) : `gh pr create … --title <titre> --body-file -`, le corps sur son
    /// entrée, puis `gh pr view <branche> … --json number,url,headRefOid`, dont la tête doit être `tete`, le sha
    /// poussé. Rend son numéro et son adresse. Un create raté, ou tué à son délai, a pu ouvrir la PR avant de mourir :
    /// la relecture de la branche se joue donc après lui quoi qu'il ait rendu, et la PR qu'elle donne sur `tete` est
    /// prise, dite sur stderr, sans que rien se rejoue. Un échec qui peut passer ([`Forge::essayer`]) vaut deux essais
    /// de plus, après chacune des [`PAUSES`]. Jamais deux PR : le create ne se rejoue que s'il a raté et que la
    /// branche, relue après la pause, n'a pas de PR ([`AUCUNE_PR`]) ; réussi, ou la relecture ratée autrement, seule la
    /// relecture se rejoue. Sinon, la branche reste poussée, et le refus dit le create puis la relecture : le corps
    /// reste dans son fichier du dossier de Lydite, que la correction nomme.
    // raccourci : ce fichier reste jusqu'à ce que la personne l'efface ; monter (l'effacer quand la PR paraît) si ces
    // fichiers s'accumulent
    pub(crate) fn ouvrir(
        &self,
        base: &str,
        branche: &str,
        titre: &str,
        corps: &str,
        tete: &str,
    ) -> Result<PrOuverte, Refus> {
        let fichier = self.dossier.join(format!("forge-{}.corps", lot()));
        fs::create_dir_all(self.dossier).and_then(|()| fs::write(&fichier, corps)).map_err(|e| {
            let preuve = format!("the body of the PR cannot be written to {}: {e}", fichier.display());
            let correction = format!(
                "The branch {branche} stays pushed, without a PR: open it yourself against {base}, or remove the \
                 branch from the remote."
            );
            Refus::new(Code::PrImpossible, preuve, correction)
        })?;
        let refus = |preuve: String| {
            let correction = format!(
                "The branch {branche} stays pushed. If it has no PR, open it yourself against {base}, with the body \
                 that Lydite kept in {} (`gh pr create --body-file`), shortened if the forge says that it is too \
                 long, or remove the branch from the remote.",
                fichier.display()
            );
            Refus::new(Code::PrImpossible, preuve, correction)
        };
        let creer = || {
            let args = ["pr", "create", "--base", base, "--head", branche, "--title", titre, "--body-file", "-"];
            self.essayer(self.gh(&args), Some(&fichier))
        };
        let relire = || self.essayer(self.gh(&["pr", "view", branche, "--json", "number,url,headRefOid"]), None);
        let mut pauses = PAUSES.into_iter();
        let mut creee = creer();
        let mut lue = relire();
        loop {
            let relue = match lue.and_then(|json| lire_pr(&json, tete).map_err(|vu| Rate { vu, passager: false })) {
                Ok(pr) => {
                    if let Err(Rate { vu, .. }) = creee {
                        eprintln!(
                            "gh pr create failed, but PR {} already carries {tete}: Lydite takes it ({vu})",
                            pr.numero
                        );
                    }
                    let _ = fs::remove_file(&fichier);
                    return Ok(pr);
                }
                Err(relue) => relue,
            };
            let vu = match &creee {
                // Réussi, le create a dit l'adresse de la PR : elle ne se perd pas.
                Ok(dit) => format!("gh pr create answered {:?}, but {}", dit.trim(), relue.vu),
                Err(Rate { vu, .. }) => format!("{vu}; the PR of the branch cannot be read back: {}", relue.vu),
            };
            let passager = relue.passager && creee.as_ref().err().is_none_or(|rate| rate.passager);
            match pauses.next() {
                Some(pause) if passager => self.patienter(pause, &vu),
                _ => return Err(refus(vu)),
            }
            // Le create raté a pu ouvrir la PR pendant la pause : il ne se rejoue que si `gh` dit qu'il n'y en a pas.
            lue = relire();
            if creee.is_err() && lue.as_ref().is_err_and(|rate| rate.vu.contains(AUCUNE_PR)) {
                creee = creer();
                lue = relire();
            }
        }
    }

    /// Remplace par `nouveau` le corps de la PR `numero`, que Lydite a écrit (`ancien`), si elle l'est encore : `gh pr
    /// view <numero> --json state,headRefOid,body` doit dire une PR ouverte ou fusionnée, à `tete`, dont le corps est
    /// `ancien` aux `\r` et aux blancs de la fin près. Alors `gh api --hostname <hôte> repos/<p>/<d>/pulls/<numero>
    /// --method PATCH -F body=@- --silent` le remplace, `nouveau` sur son entrée, sous les réglages de `gh_seul`.
    /// Pas `gh pr edit` : il lit d'abord les projets de la PR, que le jeton peut ne pas lire. Ce qui ne se remplace pas
    /// est une erreur qui dit pourquoi, sans jamais citer le corps lu : une personne a pu l'écrire.
    pub(crate) fn remplacer_le_corps(
        &self,
        numero: u64,
        tete: &str,
        ancien: &str,
        nouveau: &str,
    ) -> Result<(), String> {
        let n = numero.to_string();
        let json = self.faire(self.gh(&["pr", "view", &n, "--json", "state,headRefOid,body"]), None)?;
        let Ok(Json::Objet(pr)) = json::document(&json) else {
            return Err("gh does not return the PR as a JSON object".to_string());
        };
        let texte = |cle: &str| match pr.get(cle) {
            Some(Json::Texte(texte)) => Some(texte.as_str()),
            _ => None,
        };
        let (Some(etat), Some(oid), Some(corps)) = (texte("state"), texte("headRefOid"), texte("body")) else {
            return Err("gh gives neither the state, the head nor the body of the PR".to_string());
        };
        if etat != "OPEN" && etat != "MERGED" {
            return Err(format!("PR {numero} is {etat}"));
        }
        if oid != tete {
            return Err(format!("PR {numero} carries {oid}, not {tete}"));
        }
        let net = |corps: &str| corps.replace('\r', "").trim_end().to_string();
        if net(corps) != net(ancien) {
            return Err(format!("the body of PR {numero} is no longer the one Lydite wrote"));
        }
        let fichier = self.dossier.join(format!("forge-{}.corps", lot()));
        fs::create_dir_all(self.dossier)
            .and_then(|()| fs::write(&fichier, nouveau))
            .map_err(|e| format!("the new body cannot be written to {}: {e}", fichier.display()))?;
        let (_, chemin) = self.distant.depot.split_once('/').unwrap_or_default();
        let mut patch = self.gh_seul();
        let route = format!("repos/{chemin}/pulls/{numero}");
        patch.args(["api", "--hostname", &self.distant.hote, &route, "--method", "PATCH", "-F", "body=@-", "--silent"]);
        let fait = self.faire(patch, Some(&fichier));
        let _ = fs::remove_file(&fichier);
        fait.map(drop)
    }

    /// La CI de la PR `numero` sur `tete`, tout de suite, puis toutes les `intervalle`, `delai` au plus (15 s et 30 min
    /// au contrat). À chaque tour, dans cet ordre : la PR (`gh pr view <numero> … --json headRefOid,state,mergeable`)
    /// fermée, ou sa tête autre que `tete`, est le refus 8010 (y compris une PR fusionnée qui porte encore `avant`) ;
    /// ouverte et en conflit (`mergeable` à `CONFLICTING`), le refus 8009 ; une PR fusionnée sur `tete` se lit comme
    /// une ouverte (son `mergeable` n'a plus de sens et ne se lit pas), sauf qu'une CI rouge y est le refus 8010 (rien
    /// n'est à relancer) ; sinon les runs d'Actions de `tete` (`gh run list --commit`) et les statuts de son commit
    /// (`gh api repos/<p>/<d>/commits/<tete>/status`) se classent ensemble ([`classer`]), sans jamais de vert quand
    /// l'une des deux listes a [`COUPEE`] éléments ou plus. Un run se désigne par son workflow et son événement : le
    /// rouge d'un `push` ne se cache pas sous le vert d'un `pull_request`, hors un run annulé que remplace
    /// un autre du même workflow, parti avant qu'il finisse et 360 secondes au plus avant : un run annulé plus tard,
    /// ou sans `updatedAt`, reste un échec ([`derniers`]). Un vert dont la liste ne porte aucun run
    /// d'Actions, ou que des runs sautés, ne se croit qu'au second tour de suite : au premier, `lire_ci` attend le
    /// suivant, et si le délai passe, le refus 8008 le dit, puis donne les contrôles vus ; un tour en attente entre les
    /// deux remet le compte à zéro, et un dépôt dont la CI n'est faite que de statuts attend donc un intervalle de
    /// plus. Un tour sans verdict, ou que `gh` ne rend pas, attend le suivant ; aucun verdict dans le délai est le
    /// refus 8008, qui dit pourquoi. `avant` est, après une relance, le
    /// sha qu'elle remplace : la forge met quelques secondes à porter ce qu'on vient de pousser, et une PR ouverte qui
    /// porte encore `avant` n'a pas été changée par un autre, elle attend aussi le tour suivant.
    pub(crate) fn lire_ci(
        &self,
        numero: u64,
        tete: &str,
        avant: Option<&str>,
        intervalle: Duration,
        delai: Duration,
    ) -> Result<Ci, Refus> {
        let fin = echeance(delai);
        let mut sans_run = false;
        loop {
            let vu = match self.tour(numero, tete, avant) {
                Tour::Verdict(ci) => return Ok(ci),
                Tour::SansRun(ci) if sans_run => return Ok(ci),
                Tour::SansRun(ci) => {
                    sans_run = true;
                    format!(
                        "a green with no Actions run, or only skipped ones, is believed only when the next read says \
                         it again: {}",
                        ci.texte
                    )
                }
                Tour::Arret(refus) => return Err(refus),
                Tour::Attente(vu) => {
                    sans_run = false;
                    vu
                }
            };
            if Instant::now().checked_add(intervalle).is_none_or(|prochain| prochain > fin) {
                let secondes = delai.as_secs_f32();
                return Err(Refus::new(
                    Code::CiMuette,
                    format!("the CI of PR {numero} gave no verdict in {secondes} s: {vu}"),
                    "Look at the PR's CI on the forge; if the PR is open, merge it or retry it yourself.",
                ));
            }
            thread::sleep(intervalle);
        }
    }

    /// Un tour de [`Self::lire_ci`] : la PR d'abord, puis la CI de `tete`. Une PR `MERGED` dont la tête est `tete` a sa
    /// CI lue et classée comme celle d'une PR ouverte (mêmes runs, mêmes statuts, même garde de [`COUPEE`]), sans lire
    /// son `mergeable` ; son vert est un verdict, son rouge le refus 8010, sans verdict le tour suivant. Une PR
    /// ouverte sur `avant` attend le tour suivant ; une PR `CLOSED`, fusionnée sur une autre tête que `tete`
    /// (`avant` compris), ou ouverte sur une tête qui n'est ni `tete` ni `avant`, est le refus 8010 tout de suite.
    fn tour(&self, numero: u64, tete: &str, avant: Option<&str>) -> Tour {
        let n = numero.to_string();
        let vue = self.gh(&["pr", "view", &n, "--json", "headRefOid,state,mergeable"]);
        let json = match self.faire(vue, None) {
            Ok(json) => json,
            Err(vu) => return Tour::Attente(vu),
        };
        let Ok(Json::Objet(pr)) = json::document(&json) else {
            return Tour::Attente(format!("gh does not return the PR as a JSON object: {}", queue(json.trim())));
        };
        let texte = |cle: &str| match pr.get(cle) {
            Some(Json::Texte(texte)) => Some(texte.as_str()),
            _ => None,
        };
        let (Some(etat), Some(oid)) = (texte("state"), texte("headRefOid")) else {
            return Tour::Attente(format!("gh gives neither the state nor the head of the PR: {}", queue(json.trim())));
        };
        let arret = |code, preuve: String, correction| Tour::Arret(Refus::new(code, preuve, correction));
        let fusionnee = etat == "MERGED";
        if etat != "OPEN" && !fusionnee {
            return arret(Code::PrChangee, format!("PR {numero} is {etat}, and is no longer open"), CHANGEE);
        }
        if oid != tete {
            if avant == Some(oid) && !fusionnee {
                return Tour::Attente(format!("PR {numero} still carries {oid}, not the pushed sha {tete}"));
            }
            return arret(
                Code::PrChangee,
                format!("PR {numero} is {etat} and carries {oid}, not the pushed sha {tete}"),
                CHANGEE,
            );
        }
        if !fusionnee && texte("mergeable") == Some("CONFLICTING") {
            return arret(Code::AReintegrer, format!("PR {numero} conflicts with its base"), REINTEGRER);
        }
        // raccourci : seuls les runs d'Actions et les statuts du commit se lisent, pas les check runs d'une autre
        // application, qu'un jeton à grain fin ne lit pas ; monter vers `gh api …/commits/<sha>/check-runs` quand une
        // PR en attend un
        // raccourci : un `workflow_dispatch` lancé à la main compte comme un autre run ; un run arrêté dans les 360
        // secondes du départ d'un autre s'ôte quelle qu'en soit la cause (une règle `concurrency`, un `timeout-minutes`
        // qui y tombe, comme un délai court quand les deux runs partent ensemble, une main qui l'annule) ; un vert qui
        // porte un run se croit tout de suite, même si un autre workflow n'a pas encore paru ; monter vers les check
        // runs de l'api quand l'un des trois se montre faux
        let limite = COUPEE.to_string();
        let runs = self.gh(&["run", "list", "--commit", tete, "--limit", &limite, "--json", CHAMPS_DES_RUNS]);
        let (_, chemin) = self.distant.depot.split_once('/').unwrap_or_default();
        let mut statuts = self.gh_seul();
        let route = format!("repos/{chemin}/commits/{tete}/status?per_page={COUPEE}");
        statuts.args(["api", "--hostname", &self.distant.hote, &route]);
        let lus = self.liste(runs, None).and_then(|runs| Ok((runs, self.liste(statuts, Some("statuses"))?)));
        let (runs, statuts) = match lus {
            Ok(lus) => lus,
            Err(vu) => return Tour::Attente(vu),
        };
        let (n_runs, n_statuts) = (runs.len(), statuts.len());
        let sans_run = runs.iter().all(saute);
        let checks: Vec<Json> = runs.into_iter().chain(statuts).collect();
        match classer(&checks) {
            (Some(Couleur::Vert), texte) if n_runs >= COUPEE || n_statuts >= COUPEE => Tour::Attente(format!(
                "the PR has {n_runs} runs and {n_statuts} statuses, and gh returns at most {COUPEE} of each: \
                 a list may be cut short, and a green cannot be proven on it:\n{texte}"
            )),
            (Some(Couleur::Rouge), texte) if fusionnee => arret(
                Code::PrChangee,
                format!("PR {numero} is merged and its CI is red, nothing is left to retry:\n{texte}"),
                CHANGEE,
            ),
            (Some(Couleur::Vert), texte) if sans_run => Tour::SansRun(Ci { couleur: Couleur::Vert, texte }),
            (Some(couleur), texte) => Tour::Verdict(Ci { couleur, texte }),
            (None, texte) if texte.is_empty() => Tour::Attente("the PR has no check".into()),
            (None, texte) => Tour::Attente(format!("checks still running, or none that succeeded:\n{texte}")),
        }
    }

    /// La liste JSON que rend `commande` : le document, ou son champ `cle`. Err dit ce qui a été vu : une commande
    /// ratée, ou autre chose qu'une liste.
    fn liste(&self, commande: Command, cle: Option<&str>) -> Result<Vec<Json>, String> {
        let json = self.faire(commande, None)?;
        let lue = match (json::document(&json), cle) {
            (Ok(Json::Liste(liste)), None) => Some(liste),
            (Ok(Json::Objet(mut objet)), Some(cle)) => match objet.remove(cle) {
                Some(Json::Liste(liste)) => Some(liste),
                _ => None,
            },
            _ => None,
        };
        lue.ok_or_else(|| format!("gh does not return a list: {}", queue(json.trim())))
    }

    /// La fin du journal d'une CI rouge sur `tete` : `gh run list … --commit <tete> --json databaseId,conclusion`, puis
    /// `gh run view <id> … --log-failed` de chaque run en échec, bout à bout, coupé par `queue`. Vide sans journal : le
    /// contexte d'une relance n'a alors que ses checks.
    pub(crate) fn journal_rouge(&self, tete: &str) -> String {
        let liste = self.faire(self.gh(&["run", "list", "--commit", tete, "--json", "databaseId,conclusion"]), None);
        let Some(Ok(Json::Liste(runs))) = liste.ok().map(|liste| json::document(&liste)) else {
            return String::new();
        };
        let mut journal = String::new();
        for run in &runs {
            let Json::Objet(run) = run else { continue };
            let (Some(Json::Nombre(id)), Some(Json::Texte(conclusion))) =
                (run.get("databaseId"), run.get("conclusion"))
            else {
                continue;
            };
            let en_echec = ECHECS.contains(&conclusion.to_ascii_uppercase().as_str());
            if en_echec
                && id.bytes().all(|c| c.is_ascii_digit())
                && let Ok(log) = self.faire(self.gh(&["run", "view", id, "--log-failed"]), None)
            {
                journal.push_str(&log);
            }
        }
        queue(&journal)
    }

    /// La base `branche` n'a pas bougé depuis la vague (8009) : sa tête distante, relue ([`Forge::tete_distante`]), est
    /// un ancêtre de `tete`. Une base qui ne se relit pas compte comme une base qui a bougé : Kraken ne relance que sur
    /// ce qu'il a vu, et ne réintègre pas.
    pub(crate) fn base_a_bouge(&self, branche: &str, tete: &str) -> Result<(), Refus> {
        let refus = |preuve: String| Refus::new(Code::AReintegrer, preuve, REINTEGRER);
        let distante =
            self.tete_distante(branche).map_err(|vu| refus(format!("the base {branche} cannot be read back: {vu}")))?;
        let ancetre = jouer(self.git(&["merge-base", "--is-ancestor", &distante, tete]), self.dossier, None, DELAI);
        let ancetre = ancetre.map_err(refus)?;
        match ancetre.statut.code() {
            Some(0) => Ok(()),
            Some(1) => Err(refus(format!(
                "the base {branche} has moved: its remote head {distante} is no longer an ancestor of {tete}"
            ))),
            _ => Err(refus(ancetre.reussi().err().unwrap_or_default())),
        }
    }

    /// `x`, un sha ou un nom que git lit dans `dir`, est `p` ou l'un de ses ancêtres : `git merge-base --is-ancestor`,
    /// joué dans `dir`. Un geste qui ne part pas ou qui rate vaut non : Kraken ne retire que ce qu'il a vu dans `p`.
    pub(crate) fn dans(&self, dir: &Path, x: &str, p: &str) -> bool {
        let ancetre = git_forge(dir, &["merge-base", "--is-ancestor", x, p]);
        jouer(ancetre, self.dossier, None, DELAI).is_ok_and(|rendu| rendu.statut.success())
    }
}

/// La PR que relit `gh pr view --json number,url,headRefOid` : un numéro positif, une adresse, et `tete` pour tête.
fn lire_pr(json: &str, tete: &str) -> Result<PrOuverte, String> {
    let Ok(Json::Objet(pr)) = json::document(json) else {
        return Err(format!("gh does not read the PR back as a JSON object: {}", queue(json.trim())));
    };
    let numero = match pr.get("number") {
        Some(Json::Nombre(numero)) => numero.parse::<u64>().ok().filter(|numero| *numero > 0),
        _ => None,
    };
    let url = match pr.get("url") {
        Some(Json::Texte(url)) if !url.trim().is_empty() => Some(url),
        _ => None,
    };
    let (Some(numero), Some(url), Some(Json::Texte(oid))) = (numero, url, pr.get("headRefOid")) else {
        return Err(format!("the PR read back lacks a positive number, an address or a head: {}", queue(json.trim())));
    };
    if oid != tete {
        return Err(format!("PR {numero} read back carries {oid}, not the pushed sha {tete}"));
    }
    Ok(PrOuverte { numero, url: url.clone() })
}

/// Classe les checks, runs de `gh run list` et statuts de l'api, chacun par lui-même : un statut porte `state`, un run
/// `status` et `conclusion`, que `gh` écrit en minuscules et que Kraken lit en majuscules. Un workflow relancé laisse
/// dans la liste le run d'avant : de deux checks de même désignation, un seul compte, d'ordinaire le plus récent
/// ([`derniers`]). Un check est en cours (un run pas `COMPLETED`, un statut `PENDING` ou `EXPECTED`), en échec (son
/// issue dans [`ECHECS`]), réussi (`SUCCESS`), ou rien de cela (`NEUTRAL`, `SKIPPED`, `STALE`, une issue inconnue). La
/// CI est rouge si un check a échoué, une fois plus aucun en cours ; verte si aucun n'est en cours ni en échec et qu'au
/// moins un a réussi ; sans verdict sinon, ce que reste une PR sans check. Rend aussi une ligne par check, `<nom> :
/// <issue>`, où le nom d'un run est suivi de son événement quand `gh` le donne : `<nom> (<événement>) : <issue>`,
/// l'un et l'autre bornés ([`nom_borne`]).
fn classer(checks: &[Json]) -> (Option<Couleur>, String) {
    let (mut en_cours, mut en_echec, mut reussi) = (false, false, false);
    let mut lignes = Vec::new();
    for check in derniers(checks) {
        let champ = |cle: &str| champ_de(check, cle).to_ascii_uppercase();
        let (nom, issue, court) = if est_statut(check) {
            let etat = champ("state");
            let court = matches!(etat.as_str(), "PENDING" | "EXPECTED");
            (nom_borne(check, "context"), etat, court)
        } else if champ("status") == "COMPLETED" {
            (nom_du_run(check), champ("conclusion"), false)
        } else {
            (nom_du_run(check), champ("status"), true)
        };
        en_cours |= court;
        en_echec |= !court && ECHECS.contains(&issue.as_str());
        reussi |= !court && issue == "SUCCESS";
        lignes.push(format!("{nom} : {issue}"));
    }
    let couleur = match (en_cours, en_echec, reussi) {
        (true, _, _) => None,
        (false, true, _) => Some(Couleur::Rouge),
        (false, false, true) => Some(Couleur::Vert),
        (false, false, false) => None,
    };
    (couleur, lignes.join("\n"))
}

/// Le nom d'un run, suivi de son événement entre parenthèses quand `gh` le donne.
fn nom_du_run(run: &Json) -> String {
    match nom_borne(run, "event").as_str() {
        "" => nom_borne(run, "name"),
        evenement => format!("{} ({evenement})", nom_borne(run, "name")),
    }
}

/// Les caractères gardés d'un nom que GitHub donne à un contrôle ; au-delà, il est coupé.
const NOM_MAX: usize = 100;

/// Ce champ d'un contrôle, sur une ligne ([`en_ligne`]) et coupé à [`NOM_MAX`] caractères. Un flux du dépôt l'écrit, ou
/// toute application qui peut poser un statut sur le commit, et il va au fil, dans les refus et dans la consigne de la
/// relance.
fn nom_borne(check: &Json, cle: &str) -> String {
    // Sans être des contrôles, ils coupent une ligne chez certains lecteurs, renversent le texte ou ne s'y voient pas.
    const CACHES: [char; 7] = ['\u{61C}', '\u{200B}', '\u{200E}', '\u{200F}', '\u{2028}', '\u{2029}', '\u{FEFF}'];
    let ecrire = |nom: String, cache: &char| nom.replace(*cache, &cache.escape_unicode().to_string());
    let nom = CACHES.iter().fold(en_ligne(champ_de(check, cle)), ecrire);
    match nom.char_indices().nth(NOM_MAX) {
        Some((coupe, _)) => format!("{}…", &nom[..coupe]),
        None => nom,
    }
}

fn champ_de<'a>(check: &'a Json, cle: &str) -> &'a str {
    match check {
        Json::Objet(check) => match check.get(cle) {
            Some(Json::Texte(texte)) => texte.as_str(),
            _ => "",
        },
        _ => "",
    }
}

/// Le check est un statut (il porte `state`) et non un run.
fn est_statut(check: &Json) -> bool {
    matches!(check, Json::Objet(check) if check.contains_key("state"))
}

/// Le workflow d'un run : son `workflowDatabaseId`, un nombre dans le JSON de `gh`, car deux fichiers de workflow
/// peuvent porter le même nom ; sans lui, son `workflowName`. Le premier terme dit lequel des deux est lu, que les deux
/// ne se confondent pas ; le second est vide sans workflow lisible.
fn workflow(run: &Json) -> (u8, &str) {
    if let Json::Objet(objet) = run
        && let Some(Json::Nombre(id)) = objet.get("workflowDatabaseId")
    {
        return (1, id);
    }
    (2, champ_de(run, "workflowName"))
}

/// Ce qui désigne un check : un statut, son contexte ; un run, son workflow ([`workflow`]) et son événement. Le même
/// nom dans un autre workflow est un autre run, dont le succès ne cache pas l'échec de l'un ; le même workflow lancé
/// par un autre événement (`push`, `pull_request`) aussi. Un check sans désignation lisible (le second terme vide) ne
/// remplace aucun autre.
fn designation(check: &Json) -> (u8, &str, &str) {
    if est_statut(check) {
        (0, champ_de(check, "context"), "")
    } else {
        let (genre, workflow) = workflow(check);
        (genre, workflow, champ_de(check, "event"))
    }
}

/// Le check est un run dont la conclusion est `conclusion` (`CANCELLED`, `SKIPPED`), quelle qu'en soit la casse.
fn conclu(check: &Json, conclusion: &str) -> bool {
    !est_statut(check) && champ_de(check, "conclusion").eq_ignore_ascii_case(conclusion)
}

/// Le check est un run sauté : rien n'y a tourné.
fn saute(check: &Json) -> bool {
    conclu(check, "SKIPPED")
}

/// L'instant `cle` (`startedAt`, `createdAt` ou `updatedAt`) d'un check, tel que `gh` l'écrit ; `None` sans lui, vide,
/// ou à l'instant nul `0001-01-01T00:00:00Z` que `gh` écrit pour ce qui n'a pas commencé.
fn instant<'a>(check: &'a Json, cle: &str) -> Option<&'a str> {
    Some(champ_de(check, cle)).filter(|instant| !instant.is_empty() && !instant.starts_with("0001-01-01"))
}

/// Le check `b` est plus récent que `a`, chacun avec son rang dans la liste : par `startedAt` s'ils l'ont tous deux,
/// sinon par `createdAt` ; à instants égaux (deux runs partent souvent à la même seconde), celui dont le `databaseId`
/// est le plus grand, s'ils l'ont tous deux ; sinon `b` l'est s'il vient plus bas dans la liste.
// raccourci : les instants se comparent comme du texte (UTC et à la seconde, comme gh les écrit) ; monter vers des
// instants lus si gh change leur forme
fn plus_recent((a, rang_a): (&Json, usize), (b, rang_b): (&Json, usize)) -> bool {
    for cle in ["startedAt", "createdAt"] {
        if let (Some(avant), Some(apres)) = (instant(a, cle), instant(b, cle))
            && avant != apres
        {
            return apres > avant;
        }
    }
    let numero = |check: &Json| match check {
        Json::Objet(objet) => match objet.get("databaseId") {
            Some(Json::Nombre(id)) => id.parse::<u64>().ok(),
            _ => None,
        },
        _ => None,
    };
    if let (Some(avant), Some(apres)) = (numero(a), numero(b))
        && avant != apres
    {
        return apres > avant;
    }
    rang_b > rang_a
}

/// Les secondes de l'époque Unix d'un instant `AAAA-MM-JJTHH:MM:SSZ`, tel que `gh` l'écrit, `None` s'il n'est pas de
/// cette forme ou n'est pas un jour du calendrier (le 29 février des seules années bissextiles compris).
// raccourci : `millisecondes` (src/conduite/publication.rs) lit de même les instants du fil, d'une couche que celle-ci
// ne voit pas (tests/couches.rs) : les deux lectures se doublent ; les réunir si une couche commune les porte
fn secondes(instant: &str) -> Option<i64> {
    let octets = instant.as_bytes();
    let forme = b"dddd-dd-ddTdd:dd:ddZ";
    let colle = |(octet, modele): (&u8, &u8)| if *modele == b'd' { octet.is_ascii_digit() } else { octet == modele };
    if octets.len() != forme.len() || !octets.iter().zip(forme).all(colle) {
        return None;
    }
    let nombre = |de: usize, a: usize| instant.get(de..a)?.parse::<i64>().ok();
    let (annee, mois, jour) = (nombre(0, 4)?, nombre(5, 7)?, nombre(8, 10)?);
    let (heures, minutes, sec) = (nombre(11, 13)?, nombre(14, 16)?, nombre(17, 19)?);
    let bissextile = annee % 4 == 0 && (annee % 100 != 0 || annee % 400 == 0);
    let longueur = match mois {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if bissextile => 29,
        2 => 28,
        _ => return None,
    };
    if !(1..=longueur).contains(&jour) || heures > 23 || minutes > 59 || sec > 59 {
        return None;
    }
    // Les jours civils depuis 1970-01-01, par ères de 400 ans, l'année commençant en mars.
    let annee = if mois <= 2 { annee - 1 } else { annee };
    let (ere, annee_ere) = (annee.div_euclid(400), annee.rem_euclid(400));
    let mois_mars = if mois > 2 { mois - 3 } else { mois + 9 };
    let jour_annee = (153 * mois_mars + 2) / 5 + jour - 1;
    let jour_ere = annee_ere * 365 + annee_ere / 4 - annee_ere / 100 + jour_annee;
    let jours = ere * 146_097 + jour_ere - 719_468;
    Some(((jours * 24 + heures) * 60 + minutes) * 60 + sec)
}

/// Les secondes que GitHub laisse aux étapes d'un run annulé avant de le tuer : cinq minutes, et une de marge. Mesuré
/// sur 274 runs annulés puis remplacés de huit dépôts publics : 273 ont fini 323 s au plus après le départ de celui
/// qui les remplaçait. Un run annulé qui finit plus tard est tenu pour arrêté par autre chose, son `timeout-minutes`
/// par exemple ; GitHub écrit `cancelled` dans les deux cas.
const SECONDES_DES_ETAPES_ANNULEES: i64 = 360;

/// Le run `suite` est parti avant la fin `fin` (`updatedAt`, en secondes) d'un run annulé, et
/// `SECONDES_DES_ETAPES_ANNULEES` au plus avant : ce run annulé est tenu pour remplacé par `suite`, comme par une règle
/// `concurrency`, quelle que soit la vraie cause. Le départ est `startedAt` ou `createdAt` : un run relancé plus tard
/// change le premier et garde le second. Sans fin, sans départ ou sans instant lisible, non.
fn parti_pendant_l_arret(fin: Option<i64>, suite: &Json) -> bool {
    let Some(fin) = fin else { return false };
    ["startedAt", "createdAt"]
        .into_iter()
        .filter_map(|cle| secondes(instant(suite, cle)?))
        .any(|depart| depart <= fin && fin - depart <= SECONDES_DES_ETAPES_ANNULEES)
}

/// Les checks de la liste sans ceux qu'un autre de même désignation remplace : un workflow relancé laisse dans la liste
/// le run d'avant, et seul le plus récent compte ([`plus_recent`]). La liste garde son ordre. D'abord s'ôte tout run
/// annulé (`CANCELLED`) que suit un run plus récent du même workflow, quel que soit l'événement de celui-ci, si ce
/// run est parti avant que l'annulé finisse (`updatedAt`), et `SECONDES_DES_ETAPES_ANNULEES` au plus avant
/// ([`parti_pendant_l_arret`]) : c'est ce que laisse une règle `concurrency` commune à deux événements. Un run arrêté à
/// son `timeout-minutes` hors de ces 360 secondes reste un échec ; dedans, rien ne l'en distingue. Il ne prend la
/// place d'aucun autre, sinon il cacherait le rouge d'avant lui. Un run sauté (`SKIPPED`) n'en est pas la suite, rien
/// n'y a tourné ; annulé et sans suite, ou sans `updatedAt`, il reste un échec. Ensuite, à workflow et événement égaux,
/// un run sauté ne remplace jamais un run qui a tourné ou qui tourne, et tout autre le remplace, même plus ancien : une
/// étiquette posée par un robot relance souvent un workflow qui se saute. Un check sans désignation, que gh ne dirait
/// plus par les champs qu'on lit, ne remplace aucun autre et n'est remplacé par aucun : sinon tous se réduiraient à un
/// seul, et un succès cacherait un échec.
fn derniers(checks: &[Json]) -> Vec<&Json> {
    let suivi = |rang: usize| {
        let check = &checks[rang];
        let du_check = workflow(check);
        let fin = instant(check, "updatedAt").and_then(secondes);
        conclu(check, "CANCELLED")
            && !du_check.1.is_empty()
            && checks.iter().enumerate().any(|(autre, suite)| {
                !est_statut(suite)
                    && !saute(suite)
                    && workflow(suite) == du_check
                    && plus_recent((check, rang), (suite, autre))
                    && parti_pendant_l_arret(fin, suite)
            })
    };
    let remplace = |(a, rang_a): (&Json, usize), (b, rang_b): (&Json, usize)| match (saute(a), saute(b)) {
        (false, true) => false,
        (true, false) => true,
        _ => plus_recent((a, rang_a), (b, rang_b)),
    };
    let mut retenus: Vec<usize> = Vec::new();
    for (rang, check) in checks.iter().enumerate().filter(|&(rang, _)| !suivi(rang)) {
        let nomme = !designation(check).1.is_empty();
        match retenus.iter_mut().find(|retenu| nomme && designation(&checks[**retenu]) == designation(check)) {
            Some(retenu) if remplace((&checks[*retenu], *retenu), (check, rang)) => *retenu = rang,
            Some(_) => {}
            None => retenus.push(rang),
        }
    }
    retenus.sort_unstable();
    retenus.into_iter().map(|rang| &checks[rang]).collect()
}

pub(crate) fn en_echec(texte: &str) -> String {
    let echec = |ligne: &&str| ligne.rsplit_once(" : ").is_some_and(|(_, issue)| ECHECS.contains(&issue));
    texte.lines().filter(echec).collect::<Vec<_>>().join("\n")
}

/// Le premier commit de `log` qui n'est pas de Kraken, `(sha, auteur, committer)`, ou `None` si tous le sont. `log`
/// est le `git log --format=%H%x00%an <%ae>%x00%cn <%ce>` de la plage publiée : une ligne par commit, `<sha>`,
/// l'auteur et le committer séparés par un NUL, chacun écrit `nom <adresse>`. Un commit est de Kraken si l'un et
/// l'autre sont l'identité de [`IDENTITE`], que `git::geste` pose sur chacun de ses gestes et la main sur son
/// processus ; une ligne d'une autre forme n'est pas de lui.
// raccourci : l'identité se déclare, et un commit qui la porte sans être de Kraken passe ; monter vers des commits
// signés d'une clé de Kraken
fn commit_etranger(log: &str) -> Option<(String, String, String)> {
    let identite = |cle: &str| IDENTITE.iter().find(|(nom, _)| *nom == cle).map_or("", |&(_, valeur)| valeur);
    let kraken = |nom: &str, adresse: &str| format!("{} <{}>", identite(nom), identite(adresse));
    let attendu = format!(
        "{}\0{}",
        kraken("GIT_AUTHOR_NAME", "GIT_AUTHOR_EMAIL"),
        kraken("GIT_COMMITTER_NAME", "GIT_COMMITTER_EMAIL")
    );
    let ligne = log.lines().find(|ligne| ligne.split_once('\0').is_none_or(|(_, qui)| qui != attendu))?;
    let (sha, qui) = ligne.split_once('\0').unwrap_or((ligne, ""));
    let (auteur, committer) = qui.split_once('\0').unwrap_or((qui, ""));
    Some((sha.to_string(), auteur.to_string(), committer.to_string()))
}

/// `texte` en minuscules, caractère par caractère : sans le contexte du sigma final de `str::to_lowercase`.
fn minuscules(texte: &str) -> String {
    texte.chars().flat_map(char::to_lowercase).collect()
}

/// Un texte tel que la garde le compare : en minuscules, et sous sa forme repliée ([`replie`]), calculées une fois.
struct Texte {
    bas: String,
    replie: String,
}

impl Texte {
    fn new(texte: &str) -> Texte {
        let bas = minuscules(texte);
        let replie = replie(&bas);
        Texte { bas, replie }
    }
}

/// `bas` (déjà en minuscules) où toute suite de caractères ni lettres ni chiffres est un blanc, sans blanc de bord.
fn replie(bas: &str) -> String {
    bas.split(|c: char| !c.is_alphanumeric()).filter(|mot| !mot.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Une ligne de la garde : sa forme littérale en minuscules, et sa forme repliée si la ligne porte au moins deux mots
/// séparés par des blancs et que la forme repliée en garde deux.
struct Ligne {
    numero: usize,
    litterale: String,
    repliee: Option<String>,
}

impl Ligne {
    fn new(numero: usize, ligne: &str) -> Ligne {
        let litterale = minuscules(ligne);
        let repliee = Some(replie(&litterale))
            .filter(|forme| ligne.split_whitespace().count() >= 2 && forme.split(' ').count() >= 2);
        Ligne { numero, litterale, repliee }
    }

    /// La seule comparaison de la garde : la forme littérale paraît dans le texte en minuscules, ou la forme repliée
    /// dans le texte replié.
    fn dans(&self, texte: &Texte) -> bool {
        let replie = self.repliee.as_ref().is_some_and(|forme| texte.replie.contains(forme));
        texte.bas.contains(&self.litterale) || replie
    }
}

/// La garde de l'utilisateur : ses lignes avec leur numéro.
struct Garde {
    lignes: Vec<Ligne>,
}

impl Garde {
    /// Le numéro de la première ligne de la garde que `texte` porte.
    fn trouve(&self, texte: &Texte) -> Option<usize> {
        self.lignes.iter().find(|ligne| ligne.dans(texte)).map(|ligne| ligne.numero)
    }

    /// La preuve du refus 8005 que `lieux` (chacun son nom et son texte) méritent, ou `None` : d'abord une ligne de la
    /// garde qui paraît dans l'un d'eux, puis un des `chemins` du poste, écrit avec `\` et avec `/`, sans casse sous
    /// Windows. La preuve dit la ligne de la garde et le lieu, jamais le mot gardé ; pour un chemin, celui qu'elle a
    /// trouvé, tel que le texte le porte, sans son séparateur final. Un chemin sans nom, une racine, ne compte pas : il
    /// paraîtrait partout ; ni, pour un chemin d'un seul nom, un passage pris dans un autre chemin (`/root` dans
    /// `src/root.rs`, [`dans_un_nom`]). La lecture de `publiable` sur ce qu'il publie, et celle de `plan_publiable` sur
    /// ce que la PR reprendrait du plan : une seule, pour qu'elles ne divergent pas.
    fn dans_les_lieux(&self, lieux: &[(String, String)], chemins: &[&Path]) -> Option<String> {
        let formes: Vec<Texte> = lieux.iter().map(|(_, texte)| Texte::new(texte)).collect();
        for ligne in &self.lignes {
            if let Some(i) = formes.iter().position(|forme| ligne.dans(forme)) {
                return Some(format!("line {} of the garde file appears in {}", ligne.numero, lieux[i].0));
            }
        }
        let casse = |texte: &str| if cfg!(windows) { texte.to_lowercase() } else { texte.to_string() };
        let lieux: Vec<(&str, String)> = lieux.iter().map(|(lieu, texte)| (lieu.as_str(), casse(texte))).collect();
        for chemin in chemins.iter().filter(|chemin| chemin.file_name().is_some()) {
            let ecrit = chemin.to_string_lossy();
            let ecrit = ecrit.trim_end_matches(['/', '\\']);
            // Un chemin d'un seul nom (`/root`, `/app`) est celui d'une machine et se prend dans d'autres ; un plus
            // long, le dossier de quelqu'un, compte partout où il paraît.
            // raccourci : `/ada` n'a qu'un nom et nomme quelqu'un ; monter (n'innocenter que `/root` et `/app`) si un
            // poste en a un
            let un_nom = ecrit.matches(['/', '\\']).count() == 1;
            for forme in [ecrit.replace('\\', "/"), ecrit.replace('/', "\\")] {
                let cherche = casse(&forme);
                let porte = |texte: &str| {
                    let mut passages = texte.match_indices(&cherche);
                    passages.any(|(debut, vu)| !un_nom || !dans_un_nom(&texte[..debut], &texte[debut + vu.len()..]))
                };
                if let Some((lieu, _)) = lieux.iter().find(|(_, texte)| porte(texte)) {
                    return Some(format!("the workstation path {forme} appears in {lieu}"));
                }
            }
        }
        None
    }
}

/// Le chemin trouvé entre `avant` et `suite` est pris dans un autre : un nom le touche des deux côtés. Avant, c'est une
/// lettre ou un chiffre ASCII, `.`, `-` ou `_` ; après, une lettre ou un chiffre ASCII, que `.`, `-` et `_` peuvent
/// précéder.
/// Touché d'un seul côté, il compte, et rien ne se publie : un nom plus long (`/root-old`), un drapeau
/// (`-I/root/include`), un texte sans espace (`路径为/root的目录`).
// raccourci : un dossier `root` au milieu d'un chemin (`src/root/mod.rs`) se prend encore pour `/root` ; monter
// (l'innocenter aussi) si une personne qui travaille en root le rencontre
fn dans_un_nom(avant: &str, suite: &str) -> bool {
    avant.ends_with(|c: char| c.is_ascii_alphanumeric() || "._-".contains(c))
        && suite.trim_start_matches(['.', '-', '_']).starts_with(|c: char| c.is_ascii_alphanumeric())
}

/// Le fichier `garde` de `dossier` : absent, la garde est vide ; qui ne se lit pas, ou pas en UTF-8, est le refus 6006
/// qui nomme son chemin.
fn lire_la_garde(dossier: &Path) -> Result<Garde, Refus> {
    let chemin = dossier.join("garde");
    let texte = match fs::read_to_string(&chemin) {
        Ok(texte) => texte,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => {
            let preuve = format!("the garde file {} cannot be read: {e}", chemin.display());
            let correction = "Make it readable as UTF-8, or remove it, then retry.";
            return Err(Refus::new(Code::EntreeSortie, preuve, correction));
        }
    };
    // Un BOM UTF-8 en tête (PowerShell 5.1 en écrit un) n'est pas un mot de la ligne 1.
    let texte = texte.strip_prefix('\u{feff}').unwrap_or(&texte);
    let lignes = (1..)
        .zip(texte.lines())
        .map(|(numero, ligne)| (numero, ligne.trim()))
        .filter(|(_, ligne)| !ligne.is_empty() && !ligne.starts_with('#'))
        .map(|(numero, ligne)| Ligne::new(numero, ligne))
        .collect();
    Ok(Garde { lignes })
}

/// Les lignes qu'ajoute un diff de git (`-U0`), fichier par fichier : `les lignes ajoutées de <fichier>`, et leur
/// texte. Une ligne ajoutée commence par `+` dans un morceau (après `@@`) ; l'en-tête d'un fichier (`+++ b/…`) n'en est
/// pas une.
fn ajoutees(diff: &str) -> Vec<(String, String)> {
    let mut fichiers: Vec<(String, String)> = Vec::new();
    let mut dans_un_morceau = false;
    for ligne in diff.lines() {
        if ligne.starts_with("diff --git ") {
            dans_un_morceau = false;
        } else if ligne.starts_with("@@") {
            dans_un_morceau = true;
        } else if !dans_un_morceau && let Some(nom) = ligne.strip_prefix("+++ ") {
            fichiers.push((format!("the added lines of {}", nom_a_ecrire(nom)), String::new()));
        } else if dans_un_morceau
            && let (Some(ajout), Some((_, texte))) = (ligne.strip_prefix('+'), fichiers.last_mut())
        {
            texte.push_str(ajout);
            texte.push('\n');
        }
    }
    fichiers
}

/// La première ligne ajoutée de `diff` (de git, `-U0`) dont [`forme_de_cle`] rend un nom : le nom du fichier tel que
/// l'en-tête `+++ ` l'écrit (coupé à la première tabulation), le numéro de la ligne dans la tête et le nom de la
/// forme. Le découpage est celui d'[`ajoutees`] ; le numéro part du début de la plage `+<début>` de l'en-tête du
/// morceau et croît après chaque ligne `+` et après chaque ligne de contexte (qui commence par un blanc : même en
/// `-U0`, git en montre quand le réglage `diff.interHunkContext` de l'humain fond deux morceaux proches, et il l'écrit
/// vide, sans son blanc, quand `diff.suppressBlankEmpty` est posé avec lui), une ligne `-` ou `\` ne le change pas ;
/// une ligne de contexte, vide, `-` ou `\` n'est jamais lue comme ajoutée.
fn premiere_cle_ajoutee(diff: &str) -> Option<(&str, u64, &'static str)> {
    let mut fichier = "";
    let mut dans_un_morceau = false;
    let mut numero = 0u64;
    for ligne in diff.lines() {
        if ligne.starts_with("diff --git ") {
            dans_un_morceau = false;
        } else if ligne.starts_with("@@") {
            dans_un_morceau = true;
            numero = ligne
                .split_once(" +")
                .and_then(|(_, neuf)| neuf.split([',', ' ']).next()?.parse().ok())
                .unwrap_or_default();
        } else if !dans_un_morceau && let Some(nom) = ligne.strip_prefix("+++ ") {
            fichier = nom.split('\t').next().unwrap_or(nom);
        } else if dans_un_morceau && let Some(texte) = ligne.strip_prefix('+') {
            if let Some(forme) = forme_de_cle(texte) {
                return Some((fichier, numero, forme));
            }
            numero += 1;
        } else if dans_un_morceau && (ligne.starts_with(' ') || ligne.is_empty()) {
            numero += 1;
        }
    }
    None
}

/// Le nom de fichier à écrire dans une preuve : `a file whose name has the shape of a key` quand [`forme_de_cle`] rend
/// un nom pour `nom` ou pour [`nom_sans_echappements`] de `nom`, sinon `nom` tel quel.
fn nom_a_ecrire(nom: &str) -> &str {
    if forme_de_cle(nom).is_some() || forme_de_cle(&nom_sans_echappements(nom)).is_some() {
        "a file whose name has the shape of a key"
    } else {
        nom
    }
}

/// Le nom d'un en-tête de git où chaque échappement devient un seul blanc (un `\` suivi de trois chiffres octaux, ou
/// d'un seul autre caractère), pour que [`forme_de_cle`] y trouve une clé collée à un échappement ; un nom sans `\`
/// ne change pas.
fn nom_sans_echappements(nom: &str) -> String {
    let mut sortie = String::with_capacity(nom.len());
    let mut caracteres = nom.chars().peekable();
    while let Some(c) = caracteres.next() {
        if c != '\\' {
            sortie.push(c);
            continue;
        }
        sortie.push(' ');
        if caracteres.peek().is_some_and(|c| ('0'..='7').contains(c)) {
            for _ in 0..3 {
                if caracteres.peek().is_some_and(|c| ('0'..='7').contains(c)) {
                    caracteres.next();
                }
            }
        } else {
            caracteres.next();
        }
    }
    sortie
}

#[cfg(test)]
mod encore;
#[cfg(test)]
mod evenements;
#[cfg(test)]
mod tests;
