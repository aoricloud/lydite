//! Le mur de Lydite en arguments de bubblewrap : les règles que le rejeu de la preuve donne à srt
//! ([`crate::coeur::profil::Profil::rejeu`] : `denyRead`, `allowRead`, `allowWrite`, `denyWrite`) traduites en
//! arguments de `bwrap`, sans appeler le système. Ce que seul le disque sait (le chemin réel d'un lien, l'existence
//! d'un chemin, dossier ou fichier) est donné en entrée par l'appelant, par une fonction [`Disque`] ; cette fonction-ci
//! ne fait que de l'ordre et de la comparaison de chemins.
//!
//! Les arguments, dans cet ordre :
//!
//! ```text
//! --new-session --die-with-parent
//! --unshare-user --unshare-pid --unshare-net --unshare-ipc --unshare-uts
//! --cap-drop ALL
//! --ro-bind / /
//! <--tmpfs <dossier fermé, ou dossier caché qui mène à un chemin ouvert ([`Regles::tenus`])>>…
//! <--ro-bind <chemin lu> <chemin lu>>…
//! <--symlink <chemin réel> <lien nommé>>… ([`Regles::liens`])
//! <--bind <chemin écrit> <chemin écrit>>…
//! <--ro-bind <chemin refusé en écriture> <chemin refusé en écriture>>…
//! <--ro-bind <ancêtre> <ancêtre>>…
//! <--ro-bind /dev/null <fichier fermé>>…
//! --dev /dev --proc /proc
//! ```
//!
//! - Chaque chemin se monte à son chemin réel, des deux côtés : `bwrap` suit un lien, et monter à l'endroit du lien
//!   monterait par-dessus sa cible.
//! - Un `~` en tête d'un chemin (`~/`, `~/x`) se déplie en [`Regles::maison`] ; un chemin qui n'est pas absolu après
//!   cela est refusé par une erreur : `bwrap` ne monte que des chemins absolus, et un chemin relatif que le disque dit
//!   absent laisserait un chemin fermé ouvert.
//! - Un chemin lu ou écrit absent est sauté et rendu dans [`Natif::sautes`], que l'appelant dira. Un chemin fermé
//!   absent n'a rien à fermer : il est rendu dans [`Natif::fermes_absents`], que l'appelant dira aussi. Un chemin
//!   refusé en écriture qui est absent est sauté sans bruit.
//! - Un dossier fermé se couvre d'un `--tmpfs`, un fichier fermé de `/dev/null`. Le `--tmpfs` vient avant tout
//!   montage : un chemin lu ou écrit sous un dossier fermé est rouvert par son propre montage, qui le suit.
//! - Sous [`Regles::tenus`], ces `--tmpfs` se posent dans l'ordre des chemins, un dossier avant ce qu'il contient :
//!   aucun n'en recouvre un autre. Sans elle, dans l'ordre des chemins fermés.
//! - Un fichier fermé se couvre après tous les montages, juste avant `--dev` : `bwrap` garde le dernier montage, donc
//!   il reste fermé sous un dossier lu qui le contient. Un fichier fermé qu'un dossier fermé cache déjà, sans chemin
//!   rouvert entre les deux, n'est pas monté.
//! - Un chemin lu et écrit à la fois (le bac) est monté deux fois, en lecture seule puis en écriture : l'écriture, qui
//!   vient après, l'emporte. Un chemin refusé en écriture vient encore après, et reprend la lecture seule sous le
//!   bac : le git commun, `.vscode`.
//! - Les ancêtres épinglés sont les dossiers entre un chemin refusé en écriture et la racine écrite qui le contient
//!   (la plus profonde, ni l'un ni l'autre compris) : en lecture seule, la main ne les renomme ni ne les remplace.
//! - Un montage qui recouvrirait un chemin fermé, le sien compris, le rouvrirait : c'est une erreur, jamais un
//!   chemin fermé qui s'ouvre en silence. Seul un fichier fermé strictement contenu dans un dossier lu y échappe (voir
//!   plus haut) ; il reste refusé sous un chemin écrit, refusé en écriture ou épinglé, et quand le chemin lu est ce
//!   fichier même. Un chemin refusé en écriture que la fermeture cache, sans qu'un chemin lu ou
//!   écrit ne le rouvre, est sauté : le monter exposerait ce qu'il couvre.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Les fichiers et dossiers que la main n'écrit jamais dans le bac, s'ils y existent : ce qui s'exécute à la
/// prochaine ouverture de la forge, du shell ou de l'éditeur, et les commandes et agents de Claude Code. L'appelant
/// donne cette liste dans [`Regles::toujours`].
///
/// Second rôle : chacun de ses noms sans `/` est aussi, à la racine d'un bac, un nom de butée (un fichier que le bac
/// à sable de Claude Code pose), que les refus 7013, 7014 et 7018 et le gel ne comptent pas quand il en a la
/// forme (fichier ordinaire, vide, sans droit d'écriture, non suivi, absent du commit de départ). Y ajouter un nom
/// pour le mur relâche donc aussi ces refus pour ce nom.
///
/// La règle 7013 (`docs/refusals.md`) nomme ces noms sans `/`, dans l'ordre d'ici ; un test de `erreur` tient la
/// phrase d'accord avec cette constante.
// raccourci : un fichier de cette liste qui n'existe pas encore n'est pas refusé, à monter si une preuve en crée un ;
// et un nom ajouté ici sans `/` devient aussi une butée pour 7013, 7014 et 7018 et le gel (voir ci-dessus)
pub(crate) const TOUJOURS_REFUSES: [&str; 13] = [
    ".gitconfig",
    ".gitmodules",
    ".bashrc",
    ".bash_profile",
    ".zshrc",
    ".zprofile",
    ".profile",
    ".ripgreprc",
    ".mcp.json",
    ".vscode",
    ".idea",
    ".claude/commands",
    ".claude/agents",
];

/// Les entrées de la racine qui sont du système, et que le mur d'une main entière laisse voir : les programmes et leurs
/// bibliothèques, leurs réglages, ce que `bwrap` pose lui-même (`/dev`, `/proc`), et `/sys`, celui de la machine, en
/// lecture seule : des outils y lisent le nombre de processeurs.
// raccourci : une distribution ordinaire ; monter (`/nix`) si une main doit tourner sous NixOS
const DU_SYSTEME: [&str; 11] =
    ["/bin", "/sbin", "/lib", "/lib32", "/lib64", "/libx32", "/usr", "/etc", "/dev", "/proc", "/sys"];

/// Ce que le mur d'une main entière ferme de la racine, dont `racine` sont les entrées : tout, sauf le système et les
/// chemins que `ouverts` nomme exactement, qu'une fermeture empêcherait de monter ([`arguments`]). Un dossier posé
/// demain à la racine est donc fermé sans qu'on y pense. L'appelant les met avant les autres chemins fermés : la
/// fermeture d'un dossier recouvre celles qui sont dessous.
pub(crate) fn racine_fermee(racine: &[PathBuf], ouverts: &[PathBuf]) -> Vec<PathBuf> {
    let ouvert = |entree: &PathBuf| DU_SYSTEME.iter().any(|du| entree == Path::new(du)) || ouverts.contains(entree);
    racine.iter().filter(|entree| !ouvert(entree)).cloned().collect()
}

/// Les règles du mur, telles que srt les reçoit : un `~` en tête d'un chemin se déplie en `maison`.
pub(crate) struct Regles<'a> {
    /// Le dossier personnel, absolu, où se déplie `~`.
    pub(crate) maison: &'a Path,
    /// `denyRead` : les dossiers et fichiers fermés.
    pub(crate) fermes: &'a [PathBuf],
    /// `allowRead` : les chemins lus.
    pub(crate) lus: &'a [PathBuf],
    /// `allowWrite` : les chemins écrits, les racines écrites.
    pub(crate) ecrits: &'a [PathBuf],
    /// `denyWrite` : les chemins refusés en écriture.
    pub(crate) refuses: &'a [PathBuf],
    /// Le bac, où vivent les chemins de [`Regles::toujours`].
    pub(crate) bac: &'a Path,
    /// Recréer dans le mur un lien que [`Regles::lus`] nomme sous un dossier fermé, où il n'est plus : seul son chemin
    /// réel y est monté.
    pub(crate) liens: bool,
    /// Tenir le chemin réel de tout ce que le mur ouvre : chaque dossier qui y mène sous un dossier fermé, et que rien
    /// ne rouvre, est un montage à lui, qui ne se renomme ni ne s'ôte. Sans cela, il ne serait qu'un dossier que
    /// `bwrap` crée en mémoire, et qui se renomme. Un chemin écrit qui en contiendrait un autre d'ouvert est alors une
    /// erreur : les dossiers entre les deux y seraient ceux du disque, à la portée de la main.
    // raccourci : un lien que `lecture` nomme ([`Regles::liens`]) est recréé en mémoire, et la main peut le remplacer :
    // les dossiers qui mènent à son nom sont tenus, son chemin réel aussi, pas lui ; ce qui passe par lui une fois
    // l'agent parti n'est donc pas sûr, et `doctor` le dit ; monter si nommer son chemin réel ne suffit pas à quelqu'un
    pub(crate) tenus: bool,
    /// Les noms, relatifs au bac, toujours refusés en écriture s'ils existent : [`TOUJOURS_REFUSES`].
    pub(crate) toujours: &'a [&'a str],
}

/// Ce que le disque dit d'un chemin : absent, ou fichier ou dossier avec son chemin réel (liens suivis).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Disque {
    Absent,
    Fichier(PathBuf),
    Dossier(PathBuf),
}

/// Ce que [`arguments`] rend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Natif {
    /// Les arguments de `bwrap`, sans le programme ni la commande qu'il lance.
    pub(crate) arguments: Vec<OsString>,
    /// Les chemins lus ou écrits absents, dépliés : d'abord les lus, puis les écrits.
    pub(crate) sautes: Vec<PathBuf>,
    /// Les chemins fermés absents, dépliés : rien n'a été fermé à leur place.
    pub(crate) fermes_absents: Vec<PathBuf>,
    /// Les liens recréés ([`Regles::liens`]) : leur nom, puis leur chemin réel.
    pub(crate) liens: Vec<(PathBuf, PathBuf)>,
}

/// Un chemin que le disque connaît : son chemin réel, et s'il est un dossier.
struct Present {
    reel: PathBuf,
    dossier: bool,
}

/// Les arguments de `bwrap` des `regles`, `disque` disant ce que le disque tient de chaque chemin (voir l'en-tête).
/// Pure : `disque` est la seule chose qui touche le monde, et l'appelant la donne. Une erreur dit le montage qui
/// rouvrirait un chemin fermé, ou un chemin qui n'est pas absolu une fois `~` déplié.
pub(crate) fn arguments(regles: &Regles, disque: impl Fn(&Path) -> Disque) -> Result<Natif, String> {
    let toujours: Vec<PathBuf> = regles.toujours.iter().map(|nom| regles.bac.join(nom)).collect();
    let fermes = deplier(regles.fermes, regles.maison)?;
    let lus = deplier(regles.lus, regles.maison)?;
    let ecrits = deplier(regles.ecrits, regles.maison)?;
    let refuses = deplier(regles.refuses.iter().chain(&toujours), regles.maison)?;
    let (fermes, fermes_absents) = resoudre(&fermes, &disque);
    // Sans barre finale, un dossier avant ce qu'il contient.
    let mut nommes: Vec<PathBuf> = lus.iter().map(|lu| lu.components().collect()).collect();
    nommes.sort();
    let (lus, mut sautes) = resoudre(&lus, &disque);
    let (ecrits, sautes_ecrits) = resoudre(&ecrits, &disque);
    sautes.extend(sautes_ecrits);
    let (refuses, _) = resoudre(&refuses, &disque);

    let rouverts: Vec<&Path> = lus.iter().chain(&ecrits).map(|present| present.reel.as_path()).collect();
    // Un chemin que la fermeture cache : sous un dossier fermé, sans chemin lu ou écrit entre les deux qui le rouvre.
    let cache = |chemin: &Path| {
        let sous = |ferme: &&Present| ferme.dossier && chemin.starts_with(&ferme.reel);
        let rouvre = |ferme: &Present| rouverts.iter().any(|r| r.starts_with(&ferme.reel) && chemin.starts_with(r));
        fermes.iter().filter(sous).any(|ferme| !rouvre(ferme))
    };
    let refuses: Vec<Present> = refuses.into_iter().filter(|refuse| !cache(&refuse.reel)).collect();
    // raccourci : seul le chemin écrit au profil se regarde ; un lien au milieu d'un dossier que `lecture` ouvre, vers
    // un dossier fermé, reste mort ; monter (le nommer dans `lecture` suffit) si un outil en a un qu'on ne voit pas
    let mut liens: Vec<(PathBuf, PathBuf)> = Vec::new();
    for nomme in if regles.liens { nommes } else { Vec::new() } {
        // Sous un lien déjà recréé, le chemin se lit par lui.
        if liens.iter().any(|(lien, _)| nomme.starts_with(lien)) {
            continue;
        }
        match disque(&nomme) {
            Disque::Fichier(reel) | Disque::Dossier(reel) if reel != nomme && cache(&nomme) => {
                liens.push((nomme, reel));
            }
            _ => {}
        }
    }

    let racines: Vec<&Path> = ecrits.iter().filter(|e| e.dossier).map(|e| e.reel.as_path()).collect();
    let mut epingles: Vec<PathBuf> = Vec::new();
    for refuse in &refuses {
        for ancetre in entre(&refuse.reel, &racines) {
            let deja_refuse = refuses.iter().any(|r| r.reel == ancetre);
            if !deja_refuse && !epingles.contains(&ancetre) {
                epingles.push(ancetre);
            }
        }
    }

    // Un fichier fermé se couvre après tous les montages : un dossier lu qui le contient ne le rouvre donc pas, et seul
    // son propre montage en lecture le rouvre. Tout autre montage qui contient un chemin fermé le rouvre.
    let lus_montes = lus.iter().map(|present| (present.reel.as_path(), true));
    let autres = ecrits.iter().chain(&refuses).map(|present| (present.reel.as_path(), false));
    let montes = lus_montes.chain(autres).chain(epingles.iter().map(|ancetre| (ancetre.as_path(), false)));
    for (monte, lu) in montes {
        let rouvert = |ferme: &&Present| ferme.reel.starts_with(monte) && (ferme.dossier || !lu || ferme.reel == monte);
        if let Some(ferme) = fermes.iter().find(rouvert) {
            return Err(format!("monter {} rouvrirait {}, un chemin fermé", monte.display(), ferme.reel.display()));
        }
    }

    if regles.tenus {
        for ecrit in &ecrits {
            let dedans = |ouvert: &&&Path| **ouvert != ecrit.reel && ouvert.starts_with(&ecrit.reel);
            if let Some(ouvert) = rouverts.iter().find(dedans) {
                let (ecrit, ouvert) = (ecrit.reel.display(), ouvert.display());
                return Err(format!(
                    "the hand writes {ecrit}, and {ouvert} is inside it: take {ouvert} out of `lecture`, or move it \
                     out of that folder"
                ));
            }
        }
    }

    let mut args: Vec<OsString> = Vec::new();
    let fixes = [
        "--new-session",
        "--die-with-parent",
        "--unshare-user",
        "--unshare-pid",
        "--unshare-net",
        "--unshare-ipc",
        "--unshare-uts",
        "--cap-drop",
        "ALL",
        "--ro-bind",
        "/",
        "/",
    ];
    args.extend(fixes.map(OsString::from));
    let mut en_memoire: Vec<&Path> =
        fermes.iter().filter(|ferme| ferme.dossier).map(|ferme| ferme.reel.as_path()).collect();
    if regles.tenus {
        let noms = rouverts.iter().copied().chain(liens.iter().map(|(nomme, _)| nomme.as_path()));
        en_memoire.extend(noms.flat_map(|ouvert| ouvert.ancestors().skip(1)).filter(|mene| cache(mene)));
        en_memoire.sort();
        en_memoire.dedup();
    }
    for dossier in en_memoire {
        args.extend(["--tmpfs".into(), dossier.as_os_str().to_owned()]);
    }
    for lu in &lus {
        monter(&mut args, "--ro-bind", &lu.reel, &lu.reel);
    }
    for (nomme, reel) in &liens {
        args.extend(["--symlink".into(), reel.clone().into_os_string(), nomme.clone().into_os_string()]);
    }
    for ecrit in &ecrits {
        monter(&mut args, "--bind", &ecrit.reel, &ecrit.reel);
    }
    for refuse in &refuses {
        monter(&mut args, "--ro-bind", &refuse.reel, &refuse.reel);
    }
    for ancetre in &epingles {
        monter(&mut args, "--ro-bind", ancetre, ancetre);
    }
    // Un fichier qu'un dossier fermé cache déjà, sans chemin rouvert entre les deux, n'est pas monté.
    for ferme in fermes.iter().filter(|ferme| !ferme.dossier && !cache(&ferme.reel)) {
        monter(&mut args, "--ro-bind", Path::new("/dev/null"), &ferme.reel);
    }
    args.extend(["--dev", "/dev", "--proc", "/proc"].map(OsString::from));
    Ok(Natif { arguments: args, sautes, fermes_absents, liens })
}

/// Les `chemins` avec un `~` en tête déplié en `maison`. `Err` si l'un n'est pas absolu après cela : `maison` compris.
pub(crate) fn deplier<'a>(
    chemins: impl IntoIterator<Item = &'a PathBuf>,
    maison: &Path,
) -> Result<Vec<PathBuf>, String> {
    let mut deplies = Vec::new();
    for chemin in chemins {
        let deplie = match chemin.strip_prefix("~") {
            Ok(reste) => maison.join(reste),
            Err(_) => chemin.clone(),
        };
        // la racine seule suffit : sous Windows `/srv` n'a pas de lettre de lecteur, et les tests l'écrivent ainsi
        if !deplie.has_root() {
            return Err(format!("le chemin {} n'est pas absolu (déplié : {})", chemin.display(), deplie.display()));
        }
        deplies.push(deplie);
    }
    Ok(deplies)
}

/// Ce que `disque` sait de chacun des `chemins`, dans leur ordre : les présents par leur chemin réel, sans doublon, et
/// les absents tels que dépliés.
fn resoudre(chemins: &[PathBuf], disque: &impl Fn(&Path) -> Disque) -> (Vec<Present>, Vec<PathBuf>) {
    let (mut presents, mut absents) = (Vec::<Present>::new(), Vec::new());
    for chemin in chemins {
        let (reel, dossier) = match disque(chemin) {
            Disque::Absent => {
                absents.push(chemin.clone());
                continue;
            }
            Disque::Fichier(reel) => (reel, false),
            Disque::Dossier(reel) => (reel, true),
        };
        if !presents.iter().any(|present| present.reel == reel) {
            presents.push(Present { reel, dossier });
        }
    }
    (presents, absents)
}

/// Les dossiers entre `refuse` et la racine écrite la plus profonde qui le contient, ni l'un ni l'autre compris, de
/// la racine vers `refuse`. Aucun si aucune racine ne le contient.
fn entre(refuse: &Path, racines: &[&Path]) -> Vec<PathBuf> {
    let contenant = racines.iter().copied().filter(|racine| refuse.starts_with(racine) && *racine != refuse);
    let Some(racine) = contenant.max_by_key(|racine| racine.components().count()) else { return Vec::new() };
    let mut dossiers: Vec<PathBuf> =
        refuse.ancestors().skip(1).take_while(|ancetre| *ancetre != racine).map(Path::to_path_buf).collect();
    dossiers.reverse();
    dossiers
}

/// Un montage `option source dest`.
fn monter(args: &mut Vec<OsString>, option: &str, source: &Path, dest: &Path) {
    args.extend([option.into(), source.as_os_str().to_owned(), dest.as_os_str().to_owned()]);
}

#[cfg(test)]
mod tests;
