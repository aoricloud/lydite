//! La lecture de la ligne de commande : `Commande`, `Options`, l'usage et les drapeaux. Chaque mot a un double
//! anglais, lu exactement comme lui ; le mot français reste lu, et tout ce que Lydite écrit d'ici nomme le mot anglais.
//! Une seule différence, jugée plus loin (`mener::Geste`) : `lancer` ne lance pas une main de la sorte `commande`.

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

use super::etat::Forme;
use super::nouveau::{Demande, Langue};
use crate::coeur::erreur::{Code, Refus};
use crate::coeur::fil::NOMBRE_MAX;
use crate::coeur::profil::centimes;
use crate::coeur::texte::a_ecrire;
use crate::conduite::mener::Options;
use crate::conduite::seuil::Seuil;

mod aide;

/// L'usage, d'où la page d'une commande et la correction de sa ligne mal écrite tirent ses formes.
/// Il ne montre que les mots anglais : chacun a un double français, encore lu, que `ALIAS_COMMANDES` et
/// `ALIAS_DRAPEAUX` disent.
const USAGE: &str = concat!(
    "lydite new <folder> [--lang en|fr] [--verify \"<proof>\"] [--keep]",
    " or lydite launch <profile> \"<objective>\" [--n N] [--verify \"<command>\"] [--repo <path>]",
    " [--ceiling <dollars> --review-reserve <dollars>]",
    " or lydite launch <profile> --plan <file> [--repo <path>] [--pr <branch>]",
    " [--ceiling <dollars> --review-reserve <dollars>]",
    " or lydite launch <profile> \"<objective>\" --split --verify \"<proof>\" [--dry-run] [--repo <path>]",
    " [--pr <branch>] [--ceiling <dollars> --review-reserve <dollars>]",
    " or lydite launch <profile> --issue <n> --split --verify \"<proof>\" [--dry-run] [--repo <path>]",
    " [--pr <branch>] [--ceiling <dollars> --review-reserve <dollars>]",
    " or lydite rehearse <profile> --plan <file> --reference <commit> [--repo <path>]",
    " or lydite plan [--split] <file>",
    " or lydite remarks <file>",
    " or lydite findings <report> [--plan <id> --verify \"<proof>\"]",
    " or lydite lessons <folder>",
    " or lydite accept <profile>",
    " or lydite profile <profile>",
    " or lydite doctor [<profile>]",
    " or lydite status [--json | --live]",
    " or lydite wait [--json]",
    " or lydite stop",
    " or lydite --version",
    " or lydite memory",
    " or lydite memory recall <address>",
    " or lydite skill",
);

/// Le double français de chaque commande, qui a son mot anglais : `(français, anglais)`.
const ALIAS_COMMANDES: [(&str, &str); 8] = [
    ("lancer", "launch"),
    ("etat", "status"),
    ("attendre", "wait"),
    ("accepter", "accept"),
    ("profil", "profile"),
    ("remarques", "remarks"),
    ("constats", "findings"),
    ("lecons", "lessons"),
];

/// Le double français de chaque drapeau de `launch`, qui a son mot anglais : `(français, anglais)`.
const ALIAS_DRAPEAUX: [(&str, &str); 4] =
    [("--verifier", "--verify"), ("--depot", "--repo"), ("--decouper", "--split"), ("--observer", "--dry-run")];

/// Les drapeaux de `launch` qui prennent une valeur, chacun une fois : `--pr` et `--issue` n'y vont qu'avec
/// `--split`, `--ceiling` et `--review-reserve` que l'un avec l'autre. Ce sont les mots anglais, que `anglais` rend de
/// leur double français.
const DRAPEAUX: [&str; 7] = ["--n", "--verify", "--repo", "--pr", "--issue", "--ceiling", "--review-reserve"];

/// Les drapeaux de `launch` qui ne prennent pas de valeur, chacun une fois : `--dry-run` n'y va qu'avec `--split`.
const DRAPEAUX_SANS_VALEUR: [&str; 2] = ["--split", "--dry-run"];

/// Les drapeaux de `launch --plan`, chacun une fois avec sa valeur : les seuls qui vont avec lui.
const DRAPEAUX_PLAN: [&str; 5] = ["--plan", "--repo", "--pr", "--ceiling", "--review-reserve"];

/// Les drapeaux de `rehearse`, chacun une fois avec sa valeur.
const DRAPEAUX_EPREUVE: [&str; 3] = ["--plan", "--reference", "--repo"];

/// Les drapeaux de `new`, chacun une fois : `--keep` ne prend pas de valeur, les deux autres en prennent une.
const DRAPEAUX_NOUVEAU: [&str; 3] = ["--lang", "--verify", "--keep"];

/// Le mot anglais d'un mot que l'humain a écrit : lui-même s'il est déjà anglais, ou n'a pas de double.
fn anglais<'a>(mot: &'a str, alias: &[(&str, &'static str)]) -> &'a str {
    alias.iter().find(|(francais, _)| *francais == mot).map_or(mot, |(_, anglais)| *anglais)
}

/// Le texte d'un drapeau redit : le mot anglais, et les deux mots vus quand l'humain a mêlé les deux langues.
fn drapeau_redit(nom: &str, avant: &str, vu: &str) -> String {
    if avant == vu {
        format!("flag repeated: {nom}")
    } else {
        format!("flag repeated: {nom}, seen as « {avant} » and « {vu} »")
    }
}

/// Le mot anglais d'un drapeau de `launch` : son double français s'il en a un.
fn drapeau_anglais(arg: &OsStr) -> Option<&str> {
    arg.to_str().map(|mot| anglais(mot, &ALIAS_DRAPEAUX))
}

/// Ce que la ligne de commande demande.
#[derive(Debug, PartialEq)]
pub(crate) enum Commande {
    /// `new` : le kit d'un projet, posé dans un dossier.
    Nouveau(Demande),
    /// `launch` : la vague d'un objectif, ou de ses copies.
    Lancer(Options),
    /// La vague d'un plan. Les deux chemins gardent leur `OsString` ; `pr` est la branche du distant que `--pr` nomme,
    /// base de la PR de la vague ; `seuil`, le plafond du lancement.
    Plan { profil: String, plan: PathBuf, depot: Option<PathBuf>, pr: Option<String>, seuil: Option<Seuil> },
    /// `rehearse` : l'épreuve d'un plan, sans main. `reference` nomme le commit qui tient lieu du travail des mains.
    Epreuve { profil: String, plan: PathBuf, depot: Option<PathBuf>, reference: String },
    /// Le nom du profil dont le fichier s'accepte.
    Accepter(String),
    /// Le nom du profil que `lydite profil` dit, en lecture seule.
    Profil(String),
    /// `lydite doctor` : ce qui manque pour lancer une vague ; avec un profil, ce profil et son mur aussi.
    Doctor(Option<String>),
    /// La dernière vague du fil, ou, sous `--json`, tout le fil en un objet.
    Etat(Forme),
    /// `lydite status --live` : où en est le lancement qui tient le dossier.
    Direct,
    /// `lydite stop` : demande au lancement qui tient le dossier de s'arrêter en douceur.
    Arreter,
    /// `lydite --version` : la version du binaire, du `CARGO_PKG_VERSION` du `Cargo.toml`.
    Version,
    /// Attend la fin du lancement qui tient le dossier, puis dit la dernière vague comme `Etat`.
    Attendre(Forme),
    /// Le plan du fichier, lu comme `--plan` le lit, ou en plan découpé, sans rien lancer. Le chemin garde son
    /// `OsString`.
    LirePlan { fichier: PathBuf, decoupe: bool },
    /// Le fichier de remarques, lu comme Kraken lira celui du relecteur, sans rien lancer. Le chemin garde son
    /// `OsString`.
    LireRemarques { fichier: PathBuf },
    /// Le rapport de hermes-security, lu comme le lecteur le lit, sans rien lancer : sa liste, ou, avec `plan`, le plan
    /// d'un constat (son identité, puis la preuve). Le chemin garde son `OsString`.
    LireConstats { rapport: PathBuf, plan: Option<(String, String)> },
    /// Les leçons `.agents/skills/*/SKILL.md` du dépôt de ce dossier, lues sans rien lancer. Le chemin garde son
    /// `OsString`.
    LireLecons { dossier: PathBuf },
    /// `lydite memory` : l'index du fil, une ligne par ligne lue, en lecture seule.
    Memoire,
    /// `lydite memory recall <address>` : la ligne du fil que l'adresse ou l'empreinte nomme, en lecture seule.
    Rappel(String),
    /// `lydite skill` : écrit la skill de pilotage que ce binaire porte, sans rien lire ni écrire d'autre.
    Skill,
    /// `lydite` seul, `lydite --help` et `lydite <commande> --help` (ou `-h`) : écrit ce texte sur stdout, sans rien
    /// lire ni écrire d'autre.
    Aide(String),
}

/// Si le mot est `--help` ou `-h`, mot entier.
fn est_aide(arg: &OsStr) -> bool {
    arg == "--help" || arg == "-h"
}

/// Lit ce qui suit `memory` : rien, ou `recall <address>`. Tout autre mot, un mot de plus, une adresse qui manque ou
/// qui n'est pas de l'UTF-8 est le refus 1006, qui nomme le mot vu. Ces mots n'ont pas de double français.
fn options_memoire(args: &[OsString]) -> Result<Commande, Refus> {
    let mal_formee = |preuve: String| refus_de_ligne(Code::CommandeMalFormee, preuve);
    match args {
        [] => Ok(Commande::Memoire),
        [rappel, adresse] if rappel == "recall" => Ok(Commande::Rappel(texte(adresse, "the address")?)),
        [rappel] if rappel == "recall" => Err(mal_formee("`memory recall`: the address is missing".into())),
        [rappel, _, autre, ..] if rappel == "recall" => {
            Err(mal_formee(format!("`memory recall` takes only `<address>`, and {} follows it", mot(autre))))
        }
        [autre, ..] => {
            Err(mal_formee(format!("`memory` takes no argument but `recall <address>`, and {} follows it", mot(autre))))
        }
    }
}

/// Lit ce qui suit `lessons` : `<dossier>`, rien d'autre. Le dossier garde son `OsString`, et n'est pas un drapeau.
fn options_lire_lecons(args: &[OsString]) -> Result<Commande, Refus> {
    let mal_formee = |preuve: String| refus_de_ligne(Code::CommandeMalFormee, preuve);
    let [dossier, suite @ ..] = args else {
        return Err(mal_formee("`lessons`: the repository folder is missing".into()));
    };
    if dossier.to_str().is_some_and(|nom| nom.starts_with('-')) {
        return Err(mal_formee(format!("`lessons` wants a repository folder, and {} is a flag", mot(dossier))));
    }
    if let Some(autre) = suite.first() {
        return Err(mal_formee(format!("`lessons` takes only `<folder>`, and {} follows it", mot(autre))));
    }
    Ok(Commande::LireLecons { dossier: PathBuf::from(dossier) })
}

/// Lit ce qui suit `remarks` : `<fichier>`, rien d'autre. Le fichier garde son `OsString`, et n'est pas un drapeau :
/// un mot en `-` à sa place est le refus 1006, comme un mot de plus.
fn options_lire_remarques(args: &[OsString]) -> Result<Commande, Refus> {
    let mal_formee = |preuve: String| refus_de_ligne(Code::CommandeMalFormee, preuve);
    let [fichier, suite @ ..] = args else {
        return Err(mal_formee("`remarks`: the remarks file is missing".into()));
    };
    if fichier.to_str().is_some_and(|nom| nom.starts_with('-')) {
        return Err(mal_formee(format!("`remarks` wants the reviewer's file, and {} is a flag", mot(fichier))));
    }
    if let Some(autre) = suite.first() {
        return Err(mal_formee(format!("`remarks` takes only `<file>`, and {} follows it", mot(autre))));
    }
    Ok(Commande::LireRemarques { fichier: PathBuf::from(fichier) })
}

/// Lit ce qui suit `plan` : `[--split] <fichier>`, rien d'autre, `--decoupe` étant le double français de `--split`.
/// Le fichier garde son `OsString`, et n'est pas un drapeau : un mot en `-` à sa place est le refus 1006, comme un mot
/// de plus, car l'usage n'a pas d'autre drapeau.
fn options_lire_plan(args: &[OsString]) -> Result<Commande, Refus> {
    let mal_formee = |preuve: String| refus_de_ligne(Code::CommandeMalFormee, preuve);
    let (decoupe, reste) = match args {
        [drapeau, reste @ ..] if drapeau == "--split" || drapeau == "--decoupe" => (true, reste),
        _ => (false, args),
    };
    let [fichier, suite @ ..] = reste else {
        return Err(mal_formee("`plan`: the plan file is missing".into()));
    };
    if fichier.to_str().is_some_and(|nom| nom.starts_with('-')) {
        return Err(mal_formee(format!("`plan` wants a plan file, and {} is a flag", mot(fichier))));
    }
    if let Some(autre) = suite.first() {
        return Err(mal_formee(format!("`plan` takes only `[--split] <file>`, and {} follows it", mot(autre))));
    }
    Ok(Commande::LirePlan { fichier: PathBuf::from(fichier), decoupe })
}

/// Lit ce qui suit `findings` : `<rapport>`, puis `--plan <id>` et `--verify "<preuve>"` ensemble ou aucun, chacun une
/// fois, dans l'ordre qu'on veut ; `--verifier` est le double français de `--verify`. Le rapport garde son `OsString`,
/// et n'est pas un drapeau. Une valeur n'est jamais un des deux drapeaux, et tout autre mot est le refus 1006, qui le
/// nomme.
fn options_lire_constats(args: &[OsString]) -> Result<Commande, Refus> {
    let mal_formee = |preuve: String| refus_de_ligne(Code::CommandeMalFormee, preuve);
    let [rapport, reste @ ..] = args else {
        return Err(mal_formee("`findings`: the report file is missing".into()));
    };
    if rapport.to_str().is_some_and(|nom| nom.starts_with('-')) {
        return Err(mal_formee(format!("`findings` wants a report file, and {} is a flag", mot(rapport))));
    }
    let drapeau = |arg: &OsStr| ["--plan", "--verify"].into_iter().find(|nom| drapeau_anglais(arg) == Some(*nom));
    let (mut identite, mut preuve) = (None, None);
    // Les drapeaux vus : le mot anglais, et le mot que l'humain a écrit.
    let mut vus: Vec<(&str, &str)> = Vec::new();
    let mut reste = reste.iter();
    while let Some(vu) = reste.next() {
        let (Some(nom), Some(tape)) = (drapeau(vu), vu.to_str()) else {
            let preuve = format!(
                "`findings` takes only `<report> [--plan <id> --verify \"<proof>\"]`, and {} follows the report",
                mot(vu)
            );
            return Err(mal_formee(preuve));
        };
        if let Some((_, avant)) = vus.iter().find(|(deja, _)| *deja == nom) {
            return Err(mal_formee(drapeau_redit(nom, avant, tape)));
        }
        vus.push((nom, tape));
        let Some(valeur) = reste.next().filter(|valeur| drapeau(valeur).is_none()) else {
            return Err(mal_formee(format!("flag without a value: {nom}")));
        };
        match nom {
            "--plan" => identite = Some(texte(valeur, "the finding id")?),
            _ => preuve = Some(texte(valeur, "the command of --verify")?),
        }
    }
    let plan = match (identite, preuve) {
        (Some(identite), Some(preuve)) => Some((identite, preuve)),
        (None, None) => None,
        _ => {
            return Err(mal_formee("`findings`: --plan <id> and --verify \"<proof>\" go together, or neither".into()));
        }
    };
    Ok(Commande::LireConstats { rapport: PathBuf::from(rapport), plan })
}

/// Lit la ligne de commande ([`lire_la_ligne`]). Refusée en 1006 alors qu'elle commence par une commande, elle a pour
/// correction l'aide de cette commande à taper, puis ses seules formes ; refusée après `--version` ou `-V`, la ligne
/// qui donne la version ; sinon, la correction de [`refus_de_ligne`]. Une preuve blanche (6014) garde la sienne.
pub(crate) fn options(args: &[OsString]) -> Result<Commande, Refus> {
    lire_la_ligne(args).map_err(|mut refus| {
        let nom = args.first().and_then(|mot| mot.to_str()).map(|mot| anglais(mot, &ALIAS_COMMANDES));
        if refus.code == Code::CommandeMalFormee
            && let Some(correction) = nom.and_then(aide::correction)
        {
            refus.correction = correction;
        } else if matches!(nom, Some("--version" | "-V")) {
            refus.correction = aide::CORRECTION_DE_VERSION.into();
        }
        refus
    })
}

/// Lit la ligne : `launch` et ses drapeaux, `launch --plan`, `accept`, `status`, `plan`, `remarks` ou `findings`,
/// chacun lu aussi par son double français. `--pr` sans `--plan` ni `--split` est refusé (1006), et `--split` et
/// `--plan` s'excluent. Une ligne vide rend l'accueil. Une ligne de forme fausse est refusée en 1006 ; un premier mot
/// qui n'est pas une commande, non UTF-8 compris, en 1005, sauf si `--help` ou `-h` paraît plus loin sur une ligne de
/// plus de deux mots : c'est alors ce mot mal placé qui est refusé, en 1006.
fn lire_la_ligne(args: &[OsString]) -> Result<Commande, Refus> {
    let Some((commande, reste)) = args.split_first() else {
        return Ok(Commande::Aide(aide::ACCUEIL.into()));
    };
    // `--help` et `-h` se lisent avant tout, seuls ou juste après une commande et rien d'autre. Sur une ligne plus
    // longue ils sont refusés : un `launch` ou un `accept` y rendrait 0, le code du travail fait, sans rien faire.
    if est_aide(commande) {
        return match reste.first() {
            None => Ok(Commande::Aide(aide::liste())),
            Some(autre) => {
                let preuve = format!("{} takes no argument, and {} follows it", mot(commande), mot(autre));
                Err(refus_de_ligne(Code::CommandeMalFormee, preuve))
            }
        };
    }
    let nom = commande.to_str().map(|mot| anglais(mot, &ALIAS_COMMANDES));
    let inconnue = || refus_de_ligne(Code::CommandeInconnue, format!("{} is not a command", mot(commande)));
    if let [seul] = reste
        && est_aide(seul)
    {
        return nom.and_then(aide::page).map(Commande::Aide).ok_or_else(inconnue);
    }
    if let Some(aide) = reste.iter().find(|arg| est_aide(arg)) {
        let preuve = format!("{} is read only alone, or right after a command with nothing more", mot(aide));
        return Err(refus_de_ligne(Code::CommandeMalFormee, preuve));
    }
    match (nom, reste) {
        (Some("status"), [direct]) if direct == "--live" => Ok(Commande::Direct),
        (Some("status"), reste) => forme(reste, "status").map(Commande::Etat),
        (Some("--version"), []) | (Some("-V"), []) => Ok(Commande::Version),
        (Some("wait"), reste) => forme(reste, "wait").map(Commande::Attendre),
        (Some("stop"), []) => Ok(Commande::Arreter),
        (Some("skill"), []) => Ok(Commande::Skill),
        (Some(nom @ ("skill" | "stop")), [autre, ..]) => {
            let preuve = format!("`{nom}` takes no argument, and {} follows it", mot(autre));
            Err(refus_de_ligne(Code::CommandeMalFormee, preuve))
        }
        (Some("memory"), reste) => options_memoire(reste),
        (Some("plan"), reste) => options_lire_plan(reste),
        (Some("remarks"), reste) => options_lire_remarques(reste),
        (Some("findings"), reste) => options_lire_constats(reste),
        (Some("lessons"), reste) => options_lire_lecons(reste),
        (Some("accept"), [nom]) => Ok(Commande::Accepter(texte(nom, "the profile")?)),
        (Some("accept"), []) => Err(refus_de_ligne(Code::CommandeMalFormee, "`accept`: the profile is missing")),
        (Some("accept"), [_, autre, ..]) => {
            let preuve = format!("`accept` takes only the profile name, and {} follows it", mot(autre));
            Err(refus_de_ligne(Code::CommandeMalFormee, preuve))
        }
        (Some("profile"), [nom]) => Ok(Commande::Profil(texte(nom, "the profile")?)),
        (Some("profile"), []) => Err(refus_de_ligne(Code::CommandeMalFormee, "`profile`: the profile is missing")),
        (Some("profile"), [_, autre, ..]) => {
            let preuve = format!("`profile` takes only the profile name, and {} follows it", mot(autre));
            Err(refus_de_ligne(Code::CommandeMalFormee, preuve))
        }
        (Some("doctor"), []) => Ok(Commande::Doctor(None)),
        (Some("doctor"), [nom]) if nom.to_str().is_some_and(|nom| nom.starts_with('-')) => {
            let preuve = format!("`doctor` wants a profile name, and {} is a flag", mot(nom));
            Err(refus_de_ligne(Code::CommandeMalFormee, preuve))
        }
        (Some("doctor"), [nom]) => Ok(Commande::Doctor(Some(texte(nom, "the profile")?))),
        (Some("doctor"), [_, autre, ..]) => {
            let preuve = format!("`doctor` takes only a profile name, and {} follows it", mot(autre));
            Err(refus_de_ligne(Code::CommandeMalFormee, preuve))
        }
        (Some("launch"), reste) if contient(reste, "--plan") && contient(reste, "--split") => {
            let preuve = "`launch`: --split excludes --plan: the plan the wave plays is the one the split writes";
            Err(refus_de_ligne(Code::CommandeMalFormee, preuve))
        }
        (Some("launch"), reste) if contient(reste, "--plan") => options_plan(reste),
        (Some("launch"), reste) if contient(reste, "--pr") && !contient(reste, "--split") => Err(pr_hors_de_sa_place()),
        (Some("launch"), reste) => options_lancer(reste),
        (Some("rehearse"), reste) => options_epreuve(reste),
        (Some("new"), reste) => options_nouveau(reste),
        _ => Err(inconnue()),
    }
}

/// Lit ce qui suit `status` ou `wait` : rien, ou `--json`, qui n'a pas de double français, pas plus que `--live`, que
/// `status` seul lit avant. Tout autre mot, ou un de plus, est le refus 1006, qui le nomme.
fn forme(args: &[OsString], commande: &str) -> Result<Forme, Refus> {
    let autre = match args {
        [] => return Ok(Forme::Texte),
        [json] if json == "--json" => return Ok(Forme::Json),
        [json, autre, ..] if json == "--json" => autre,
        [direct, autre, ..] if direct == "--live" && commande == "status" => autre,
        [autre, ..] => autre,
    };
    let permis = if commande == "status" { "only `--json` or `--live`, not both" } else { "no argument but `--json`" };
    let preuve = format!("`{commande}` takes {permis}, and {} follows it", mot(autre));
    Err(refus_de_ligne(Code::CommandeMalFormee, preuve))
}

/// Lit ce qui suit `launch` quand `--plan` y paraît : le profil, premier mot et pas un drapeau, puis
/// `--plan <fichier>`, `--repo <chemin>`, `--pr <branche>`, et `--ceiling` avec `--review-reserve` ([`seuil_de`]),
/// chacun une fois avec sa valeur, dans l'ordre
/// qu'on veut. Un chemin garde son `OsString`, et une valeur n'est jamais l'un de ces drapeaux. La branche de
/// `--pr` ne commence pas par `-` : git la prendrait pour une option. Tout autre mot (`--n`, `--verify`, un
/// objectif) est le refus 1006, qui le nomme : un drapeau ignoré en silence ferait croire à n copies, ou à une
/// autre preuve.
fn options_plan(args: &[OsString]) -> Result<Commande, Refus> {
    let mal_formee = |preuve: String| refus_de_ligne(Code::CommandeMalFormee, preuve);
    let [profil, reste @ ..] = args else {
        return Err(mal_formee("`launch`: the profile is missing".into()));
    };
    if profil.to_str().is_some_and(|nom| nom.starts_with('-')) {
        return Err(mal_formee(format!("`launch`: the first word is the profile, and {} is a flag", mot(profil))));
    }
    let profil = texte(profil, "the profile")?;
    let drapeau = |arg: &OsStr| {
        let anglais = drapeau_anglais(arg)?;
        DRAPEAUX_PLAN.into_iter().find(|nom| *nom == anglais)
    };
    let (mut plan, mut depot, mut pr, mut plafond, mut reserve) = (None, None, None, None, None);
    // Les drapeaux vus : le mot anglais, et le mot que l'humain a écrit.
    let mut vus: Vec<(&str, &str)> = Vec::new();
    let mut reste = reste.iter();
    while let Some(vu) = reste.next() {
        let (Some(nom), Some(tape)) = (drapeau(vu), vu.to_str()) else {
            let preuve = format!(
                "with --plan, only --plan, --repo, --pr, --ceiling and --review-reserve go after the profile, and {} \
                 is not one of them",
                mot(vu)
            );
            return Err(mal_formee(preuve));
        };
        if let Some((_, avant)) = vus.iter().find(|(deja, _)| *deja == nom) {
            return Err(mal_formee(drapeau_redit(nom, avant, tape)));
        }
        vus.push((nom, tape));
        let Some(valeur) = reste.next().filter(|valeur| drapeau(valeur).is_none()) else {
            return Err(mal_formee(format!("flag without a value: {nom}")));
        };
        match nom {
            "--plan" => plan = Some(PathBuf::from(valeur)),
            "--repo" => depot = Some(PathBuf::from(valeur)),
            "--ceiling" => plafond = Some(montant(nom, valeur)?),
            "--review-reserve" => reserve = Some(montant(nom, valeur)?),
            _ => pr = Some(branche_de_pr(valeur)?),
        }
    }
    let Some(plan) = plan else {
        return Err(mal_formee("`launch --plan`: `--plan <file>` is missing".into()));
    };
    Ok(Commande::Plan { profil, plan, depot, pr, seuil: seuil_de(plafond, reserve)? })
}

/// Le montant que donne `--ceiling` ou `--review-reserve`, en micro-dollars : un nombre positif de dollars, deux
/// décimales au plus, comme le `plafond` d'un profil.
fn montant(nom: &str, valeur: &OsStr) -> Result<u64, Refus> {
    let lu = valeur.to_str().and_then(centimes).and_then(|centimes| centimes.checked_mul(10_000));
    lu.ok_or_else(|| {
        let preuve =
            format!("{nom} wants a positive number of dollars, two decimals at most (12.50), not {}", mot(valeur));
        refus_de_ligne(Code::CommandeMalFormee, preuve)
    })
}

/// Le plafond d'un lancement : ses deux montants ensemble, ou aucun. Un plafond sans réserve pourrait finir sans de
/// quoi relire, et une réserve sans plafond ne bornerait rien.
fn seuil_de(plafond: Option<u64>, reserve: Option<u64>) -> Result<Option<Seuil>, Refus> {
    match (plafond, reserve) {
        (Some(plafond), Some(reserve)) => Ok(Some(Seuil { plafond, reserve })),
        (None, None) => Ok(None),
        _ => {
            let preuve = "`launch`: --ceiling <dollars> and --review-reserve <dollars> go together, or neither";
            Err(refus_de_ligne(Code::CommandeMalFormee, preuve))
        }
    }
}

/// Lit ce qui suit `rehearse` : le profil, premier mot et pas un drapeau, puis `--plan <fichier>`,
/// `--reference <commit>` et `--repo <chemin>`, chacun une fois avec sa valeur, dans l'ordre qu'on veut. Un chemin
/// garde son `OsString`, et une valeur n'est jamais l'un des trois drapeaux. Tout autre mot est le refus 1006, qui le
/// nomme.
fn options_epreuve(args: &[OsString]) -> Result<Commande, Refus> {
    let mal_formee = |vu: &str| refus_de_ligne(Code::CommandeMalFormee, format!("`rehearse`: {vu}"));
    let drapeau = |arg: &OsStr| DRAPEAUX_EPREUVE.into_iter().find(|nom| drapeau_anglais(arg) == Some(*nom));
    let (profil, reste) = match args {
        [profil, reste @ ..] if !profil.to_string_lossy().starts_with('-') => (texte(profil, "the profile")?, reste),
        _ => return Err(mal_formee("the profile is missing")),
    };
    let mut vus: Vec<(&str, &OsString)> = Vec::new();
    for paire in reste.chunks(2) {
        let Some(nom) = drapeau(&paire[0]) else {
            let vu = mot(&paire[0]);
            return Err(mal_formee(&format!(
                "only --plan, --reference and --repo go after the profile, and {vu} is not one of them"
            )));
        };
        if vus.iter().any(|(deja, _)| *deja == nom) {
            return Err(mal_formee(&format!("flag repeated: {nom}")));
        }
        let Some(valeur) = paire.get(1).filter(|valeur| drapeau(valeur).is_none()) else {
            return Err(mal_formee(&format!("flag without a value: {nom}")));
        };
        vus.push((nom, valeur));
    }
    let valeur = |nom: &str| vus.iter().find(|(vu, _)| *vu == nom).map(|(_, valeur)| *valeur);
    let (Some(plan), Some(reference)) = (valeur("--plan"), valeur("--reference")) else {
        return Err(mal_formee("it wants --plan <file> and --reference <commit>"));
    };
    let reference = texte(reference, "the reference")?;
    Ok(Commande::Epreuve { profil, plan: plan.into(), depot: valeur("--repo").map(PathBuf::from), reference })
}

/// Lit ce qui suit `new` : le dossier, premier mot et pas un drapeau, puis `--lang <en|fr>`, `--verify "<preuve>"` et
/// `--keep`, chacun une fois, dans l'ordre qu'on veut. Le dossier garde son `OsString` ; vide, comme une variable sans
/// valeur dans un script, il manque, au lieu d'être le dossier courant. Une valeur n'est jamais l'un des trois
/// drapeaux. Tout autre mot est le refus 1006, qui le nomme.
fn options_nouveau(args: &[OsString]) -> Result<Commande, Refus> {
    let mal_formee = |vu: &str| refus_de_ligne(Code::CommandeMalFormee, format!("`new`: {vu}"));
    let drapeau = |arg: &OsStr| DRAPEAUX_NOUVEAU.into_iter().find(|nom| drapeau_anglais(arg) == Some(*nom));
    let (dossier, reste) = match args {
        [premier, ..] if premier.to_string_lossy().starts_with('-') => {
            let vu = format!("the folder comes first, right after `new`, and {} is a flag", mot(premier));
            return Err(mal_formee(&vu));
        }
        [dossier, reste @ ..] if !dossier.is_empty() => (dossier, reste),
        _ => return Err(mal_formee("the folder is missing")),
    };
    let mut demande = Demande { dossier: dossier.into(), langue: Langue::Anglais, preuve: None, garder: false };
    let mut vus = Vec::new();
    let mut reste = reste.iter();
    while let Some(vu) = reste.next() {
        let Some(nom) = drapeau(vu) else {
            let vu = mot(vu);
            return Err(mal_formee(&format!(
                "only --lang, --verify and --keep go after the folder, and {vu} is not one of them"
            )));
        };
        if vus.contains(&nom) {
            return Err(mal_formee(&format!("flag repeated: {nom}")));
        }
        vus.push(nom);
        if nom == "--keep" {
            demande.garder = true;
            continue;
        }
        let Some(valeur) = reste.next().filter(|valeur| drapeau(valeur).is_none()) else {
            return Err(mal_formee(&format!("flag without a value: {nom}")));
        };
        if nom == "--verify" {
            demande.preuve = Some(preuve_d_une_ligne(valeur)?);
            continue;
        }
        demande.langue = match valeur.to_str() {
            Some("en") => Langue::Anglais,
            Some("fr") => Langue::Francais,
            _ => return Err(mal_formee(&format!("--lang wants en or fr, not {}", mot(valeur)))),
        };
    }
    Ok(Commande::Nouveau(demande))
}

/// La preuve de `new`, sans les blancs du bord : elle s'écrit telle quelle dans une ligne de deux fichiers. Blanche,
/// c'est le refus 6014, comme pour `launch`. Sur plusieurs lignes (YAML en coupe une aussi à U+2028 et U+2029), ou avec
/// un caractère de contrôle, elle casserait la vérification de GitHub, et `${{` y deviendrait autre chose que la
/// commande : le refus 1006.
fn preuve_d_une_ligne(valeur: &OsStr) -> Result<String, Refus> {
    let preuve = texte(valeur, "the command of --verify")?.trim().to_string();
    if preuve.is_empty() {
        let correction = "Give --verify the command that proves the work, for example \"cargo test\", or drop it: \
                          AGENTS.md then keeps its bracket, and the GitHub check is not written.";
        return Err(Refus::new(Code::PreuveVide, "--verify is a blank command", correction));
    }
    if preuve.contains(a_ecrire) || preuve.contains(['\u{2028}', '\u{2029}']) || preuve.contains("${{") {
        let vu = format!(
            "`new`: --verify wants one line, with no control character and no `${{{{`, which GitHub replaces before it \
             runs the command, not {preuve:?}"
        );
        return Err(refus_de_ligne(Code::CommandeMalFormee, vu));
    }
    Ok(preuve)
}

/// La branche que `--pr` nomme : un texte UTF-8 qui ne commence pas par `-`, car git la lirait comme une option.
fn branche_de_pr(valeur: &OsStr) -> Result<String, Refus> {
    let branche = texte(valeur, "the branch of --pr")?;
    if branche.starts_with('-') {
        let preuve = format!("--pr wants a branch name, which does not start with `-`, not {}", mot(valeur));
        return Err(refus_de_ligne(Code::CommandeMalFormee, preuve));
    }
    Ok(branche)
}

/// Lit ce qui suit `launch` : le profil, l'objectif, puis les drapeaux, chacun une fois avec sa valeur, sauf
/// `--split` et `--dry-run`, qui n'en prennent pas. Un drapeau à la place du profil, de l'objectif ou d'une valeur est
/// refusé (1006), et une faute de frappe sur l'un d'eux aussi : un objectif qui commence par `-` et n'est pas une liste
/// (`--plan=x`, `-dry-run`), une preuve qui commence par `-`. `--n` va de 1 à `NOMBRE_MAX`, la borne que le fil lit.
/// `--verify` refusé blanc (6014) : rejouée, une commande blanche réussirait toujours et ferait prendre toute main pour
/// prouvée ; et sur plusieurs lignes (1006), dont une coquille ne rend le code que d'une. `--repo` garde son
/// `OsString` : un chemin n'est pas forcément de l'UTF-8. `--split` demande `--verify` et un objectif d'une ligne, et
/// exclut `--n` ;
/// `--dry-run` et `--pr` ne vont qu'avec lui. `--issue <n>`, un entier positif, tient lieu d'objectif : le profil
/// n'est suivi que des drapeaux, un objectif donné avec lui est refusé, et il ne va qu'avec `--split` (1006).
/// `--ceiling` et `--review-reserve` vont ensemble, sous toutes les formes ([`seuil_de`]).
fn options_lancer(args: &[OsString]) -> Result<Commande, Refus> {
    let manquant = |manque: &str| refus_de_ligne(Code::CommandeMalFormee, format!("`launch`: {manque}"));
    let est_drapeau = |arg: &OsStr| drapeau_anglais(arg).is_some_and(drapeau_connu);
    let par_issue = contient(args, "--issue");
    let (profil, objectif, reste) = if par_issue {
        let [profil, reste @ ..] = args else {
            return Err(manquant("the profile is missing"));
        };
        if est_drapeau(profil) {
            return Err(manquant("the profile is missing"));
        }
        if let Some(objectif) = reste.first().filter(|arg| !est_drapeau(arg)) {
            let preuve = format!(
                "`launch`: --issue replaces the objective, which is not given with it, and {} is one",
                mot(objectif)
            );
            return Err(refus_de_ligne(Code::CommandeMalFormee, preuve));
        }
        (profil, String::new(), reste)
    } else {
        let [profil, objectif, reste @ ..] = args else {
            return Err(manquant(if args.is_empty() {
                "the profile and the objective are missing"
            } else {
                "the objective is missing"
            }));
        };
        for (arg, manque) in
            [(profil, "the profile and the objective are missing"), (objectif, "the objective is missing")]
        {
            if est_drapeau(arg) {
                return Err(manquant(manque));
            }
        }
        // `- a` commence une liste ; `-dry-run` et `--plan=x`, une faute de frappe. Une vraie phrase qui commence par
        // un tiret est refusée aussi : ce refus ne coûte rien, une faute de frappe qui passe coûte une main.
        if objectif.to_str().is_some_and(|objectif| objectif.starts_with('-') && !objectif.starts_with("- ")) {
            let faute = "is not an objective: check the spelling of the flag, write its value as a separate word, or \
                         begin the objective with another word";
            return Err(manquant(&format!("{} {faute}", mot(objectif))));
        }
        (profil, texte(objectif, "the objective")?, reste)
    };
    let mut o = Options {
        profil: texte(profil, "the profile")?,
        objectif,
        n: 1,
        verifier: None,
        depot: None,
        decouper: false,
        observer: false,
        pr: None,
        issue: None,
        seuil: None,
    };
    let (mut plafond, mut reserve) = (None, None);
    // Les drapeaux vus : le mot anglais, et le mot que l'humain a écrit.
    let mut vus: Vec<(&str, &str)> = Vec::new();
    let mut reste = reste.iter();
    while let Some(drapeau) = reste.next() {
        // Un mot qui n'est pas de l'UTF-8 n'est aucun drapeau : le texte vide n'en est pas un.
        let tape = drapeau.to_str().unwrap_or_default();
        let nom = anglais(tape, &ALIAS_DRAPEAUX);
        if !drapeau_connu(nom) {
            return Err(refus_de_ligne(Code::CommandeMalFormee, format!("unknown flag: {}", mot(drapeau))));
        }
        if let Some((_, avant)) = vus.iter().find(|(deja, _)| *deja == nom) {
            return Err(refus_de_ligne(Code::CommandeMalFormee, drapeau_redit(nom, avant, tape)));
        }
        vus.push((nom, tape));
        match nom {
            "--split" => {
                o.decouper = true;
                continue;
            }
            "--dry-run" => {
                o.observer = true;
                continue;
            }
            _ => {}
        }
        let Some(valeur) = reste.next().filter(|valeur| !est_drapeau(valeur)) else {
            return Err(refus_de_ligne(Code::CommandeMalFormee, format!("flag without a value: {nom}")));
        };
        match nom {
            "--n" => {
                let n = valeur.to_str().and_then(|n| n.parse().ok()).filter(|n| (1..=NOMBRE_MAX).contains(n));
                o.n = n.ok_or_else(|| {
                    let preuve = format!("--n wants an integer from 1 to {NOMBRE_MAX}, not {}", mot(valeur));
                    refus_de_ligne(Code::CommandeMalFormee, preuve)
                })?;
            }
            "--verify" => {
                let commande = texte(valeur, "the command of --verify")?;
                if commande.trim().is_empty() {
                    return Err(Refus::new(
                        Code::PreuveVide,
                        format!("--verify is {commande:?}, a blank command"),
                        "Give --verify a command that is not blank, the one Lydite replays in each worktree. Without \
                         --split, you can also drop --verify: the work then rests only on the hand's PREUVE: line, \
                         and stays declared.",
                    ));
                }
                if commande.trim_start().starts_with('-') {
                    let preuve = format!("--verify wants a command, and {} looks like a flag", mot(valeur));
                    return Err(refus_de_ligne(Code::CommandeMalFormee, preuve));
                }
                if commande.trim().contains(['\n', '\r']) {
                    let preuve = format!(
                        "--verify wants one line, not {commande:?}: a shell may give the exit code of one line only; \
                         write it on one line, its commands joined with &&, or put them in a script that stops at its \
                         first failure (set -e in sh)"
                    );
                    return Err(refus_de_ligne(Code::CommandeMalFormee, preuve));
                }
                o.verifier = Some(commande);
            }
            "--pr" => o.pr = Some(branche_de_pr(valeur)?),
            "--ceiling" => plafond = Some(montant(nom, valeur)?),
            "--review-reserve" => reserve = Some(montant(nom, valeur)?),
            "--issue" => {
                let n = valeur.to_str().and_then(|n| n.parse::<u64>().ok()).filter(|n| *n > 0);
                o.issue = Some(n.ok_or_else(|| {
                    let preuve = format!("--issue wants an issue number, a positive integer, not {}", mot(valeur));
                    refus_de_ligne(Code::CommandeMalFormee, preuve)
                })?);
            }
            _ => o.depot = Some(valeur.into()),
        }
    }
    o.seuil = seuil_de(plafond, reserve)?;
    let mal_formee = |preuve: &str| refus_de_ligne(Code::CommandeMalFormee, preuve);
    if o.observer && !o.decouper {
        return Err(mal_formee("`launch`: --dry-run goes only with --split"));
    }
    if o.issue.is_some() && !o.decouper {
        return Err(mal_formee(
            "`launch`: --issue goes only with --split: the issue is split into a plan, which the wave plays",
        ));
    }
    if o.decouper && vus.iter().any(|(nom, _)| *nom == "--n") {
        return Err(mal_formee("`launch`: --split excludes --n: the split plan sets its own tasks, hence its hands"));
    }
    if o.decouper && o.verifier.is_none() {
        return Err(mal_formee(
            "`launch`: --split requires --verify \"<proof>\", the wave's proof, which only the human gives",
        ));
    }
    // L'en-tête du plan, `objectif : <une ligne>`, n'en tient qu'une.
    if o.decouper && o.objectif.contains(['\n', '\r']) {
        return Err(mal_formee(&format!("`launch`: --split wants a one-line objective, not {:?}", o.objectif)));
    }
    Ok(Commande::Lancer(o))
}

/// Si le mot anglais est un drapeau de `launch` que `options_lancer` lit.
fn drapeau_connu(nom: &str) -> bool {
    DRAPEAUX.contains(&nom) || DRAPEAUX_SANS_VALEUR.contains(&nom)
}

fn pr_hors_de_sa_place() -> Refus {
    refus_de_ligne(Code::CommandeMalFormee, "`launch`: --pr goes only with --plan <file> or --split")
}

/// Si un des mots paraît, sous son nom anglais ou sous son double français.
fn contient(args: &[OsString], drapeau: &str) -> bool {
    args.iter().any(|arg| drapeau_anglais(arg) == Some(drapeau))
}

/// Un refus de la ligne, avec la correction d'une ligne qui ne commence pas par une commande : [`options`] la remplace
/// pour une ligne qui commence par une commande, par `--version` ou par `-V`.
fn refus_de_ligne(code: Code, preuve: impl Into<String>) -> Refus {
    Refus::new(code, preuve, aide::correction_sans_commande())
}

fn mot(arg: &OsStr) -> String {
    arg.to_str().map_or_else(|| format!("{arg:?}"), |texte| format!("« {texte} »"))
}

fn texte(arg: &OsStr, quoi: &str) -> Result<String, Refus> {
    arg.to_str()
        .map(str::to_string)
        .ok_or_else(|| refus_de_ligne(Code::CommandeMalFormee, format!("{quoi} must be UTF-8 text, not {}", mot(arg))))
}

#[cfg(test)]
mod tests;
