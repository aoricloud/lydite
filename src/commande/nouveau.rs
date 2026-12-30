//! `lydite new <folder>` : pose le kit d'un projet dans le dossier d'une personne, et ne fait rien d'autre. Les textes
//! des fichiers vivent dans `kit/`, un dossier par langue, et voyagent dans le binaire. La commande n'écrit que sous ce
//! dossier, liens de dossier suivis ; elle ne lit ni profil ni dossier de Lydite, ne lance rien et n'ouvre aucune
//! connexion.
//!
//! Elle ne remplace jamais un fichier : un seul des siens déjà là, et rien ne s'écrit (6041), sauf sous `--keep`, qui
//! laisse ceux-là tels quels et pose ceux qui manquent. Aucun mot ne remplace : `DECISIONS.md` porte les mots d'une
//! personne, et elle seule l'efface. Une écriture ratée (6006) laisse les fichiers déjà posés : la même commande, avec
//! `--keep`, pose le reste.

use std::fs;
use std::io::{self, Write};
use std::path::{MAIN_SEPARATOR_STR, Path, PathBuf};
use std::process::ExitCode;

use super::memoire::ecrire_d_un_bloc;
use crate::coeur::erreur::{Code, Refus};
use crate::coeur::texte::a_ecrire;

/// Ce que la ligne de commande demande.
#[derive(Debug, PartialEq)]
pub(crate) struct Demande {
    pub(crate) dossier: PathBuf,
    pub(crate) langue: Langue,
    /// La commande qui prouve le travail, une ligne : elle remplit le crochet d'`AGENTS.md`, et fait poser la
    /// vérification de GitHub.
    pub(crate) preuve: Option<String>,
    /// `--keep` : un fichier déjà là reste tel quel, et les autres se posent.
    pub(crate) garder: bool,
}

/// La langue des fichiers et de ce que la commande en dit : le rang de chaque paire ci-dessous.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Langue {
    Anglais,
    Francais,
}

/// Un fichier du kit, dans les deux langues.
struct Fichier {
    /// Sa place sous le dossier du projet, écrite avec `/`.
    place: [&'static str; 2],
    /// À quoi il sert, dit quand il se pose.
    role: [&'static str; 2],
    texte: [&'static str; 2],
}

/// Le kit. Le dernier fichier, la vérification de GitHub, ne se pose qu'avec une preuve. [`poser`] en lit les rangs :
/// 0 les consignes, 1 le renvoi, 2 la page d'état, 4 la fiche, 5 la vérification.
const KIT: [Fichier; 6] = [
    Fichier {
        place: ["AGENTS.md"; 2],
        role: [
            "what your agent must know, with brackets to fill in",
            "ce que ton agent doit savoir, avec des crochets à remplir",
        ],
        texte: [include_str!("../../kit/en/AGENTS.md"), include_str!("../../kit/fr/AGENTS.md")],
    },
    // Le texte est ici et non dans `kit/` : une session de Claude Code l'y lirait comme une consigne pour ce dépôt.
    Fichier {
        place: ["CLAUDE.md"; 2],
        role: ["one line that sends to AGENTS.md", "une ligne qui renvoie à AGENTS.md"],
        texte: ["@AGENTS.md\n"; 2],
    },
    Fichier {
        place: ["STATE.md", "ETAT.md"],
        role: ["where things stand", "où on en est"],
        texte: [include_str!("../../kit/en/STATE.md"), include_str!("../../kit/fr/ETAT.md")],
    },
    Fichier {
        place: ["DECISIONS.md"; 2],
        role: ["what you decided, in your own words", "tes décisions, avec tes mots"],
        texte: [include_str!("../../kit/en/DECISIONS.md"), include_str!("../../kit/fr/DECISIONS.md")],
    },
    // La fiche décrit le projet à un programme qui le montre. Aucune commande de Lydite ne la lit, sauf celle-ci quand
    // elle la garde : une commande ou une limite tirée d'elle serait hors de tout accord.
    Fichier {
        place: ["lydite.project"; 2],
        role: ["a card, for a program that shows this project", "une fiche, pour un programme qui montre ce projet"],
        texte: [include_str!("../../kit/en/lydite.project"), include_str!("../../kit/fr/lydite.project")],
    },
    Fichier {
        place: [".github/workflows/check.yml", ".github/workflows/preuve.yml"],
        role: [
            "for GitHub, at the root of a repository: your check, run on every pull request",
            "pour GitHub, à la racine d'un dépôt : ta preuve, rejouée à chaque demande de fusion",
        ],
        texte: [include_str!("../../kit/en/check.yml"), include_str!("../../kit/fr/preuve.yml")],
    },
];

/// Le crochet de la preuve dans `AGENTS.md`.
const CROCHET_DES_CONSIGNES: [&str; 2] = [
    "[fill in: an exact command, a total to add up again, or \"I read it and say yes\"]",
    "[à remplir : une commande exacte, un total à recompter, ou « je relis et je dis oui »]",
];

/// Le nom du projet dans la fiche, tant que personne ne l'a dit : un commentaire, que personne ne prend pour un nom.
const NOM_A_DIRE: [&str; 2] = ["# nom = [fill in: the name of the project]", "# nom = [à remplir : le nom du projet]"];

/// Le crochet de la preuve dans la vérification de GitHub, et dans la fiche, où il est en commentaire.
const CROCHET_DE_LA_VERIFICATION: [&str; 2] = [
    "[fill in: the command of the check, for example cargo test]",
    "[à remplir : la commande de la preuve, par exemple cargo test]",
];

/// Ce que la commande dit d'un fichier posé, d'un fichier gardé, et de la preuve reçue. Elle redit la preuve parce
/// qu'une coquille peut l'avoir changée en route : PowerShell 5.1 en ôte les guillemets, sans rien dire.
const POSE: [&str; 2] = ["written", "posé"];
const GARDE: [&str; 2] = ["kept", "gardé"];
const PREUVE: [&str; 2] = ["The check: ", "La preuve : "];

/// Ce qui manque à un fichier gardé pour servir avec les autres : la ligne qui mène à eux, ou la preuve. La commande ne
/// reconnaît que des mots exacts : ce que le fichier dit autrement, elle ne le voit pas, et elle le dit.
const AJOUTER: [&str; 2] = [
    "What was kept has not changed. Add this, or replace the older line, unless it says the same in other words:\n",
    "Ce qui est gardé n'a pas changé. Ajoute ceci, ou remplace l'ancienne ligne, sauf si c'est dit autrement :\n",
];
const MENER: [&str; 2] = ["- in CLAUDE.md, this line: @AGENTS.md\n", "- dans CLAUDE.md, cette ligne : @AGENTS.md\n"];
const LIRE: [&str; 2] = [
    "- in AGENTS.md, this line: At the start of a session, read `STATE.md` and `DECISIONS.md`, and keep them up to \
     date.\n",
    "- dans AGENTS.md, cette ligne : Au début d'une séance, lis `ETAT.md` et `DECISIONS.md`, et tiens-les à jour.\n",
];
const PORTER: [[&str; 2]; 2] = [["- in ", ", the check: "], ["- dans ", ", la preuve : "]];
const INSCRIRE: [&str; 2] =
    ["- in lydite.project, this line: preuve = ", "- dans lydite.project, cette ligne : preuve = "];

/// Ce qui reste à la personne, code ou pas.
const RESTE: [&str; 2] = [
    "What is left to you:

1. Go into the project folder, open your coding agent there, and tell it: read AGENTS.md, then ask me what is left
   to fill in.
2. Keep your keys out of this folder, and forbid your agent to read them, in its own settings. At most, that stops
   its reading tool: a script it runs, or a search, can still read them.
",
    "Ce qui te reste à faire :

1. Va dans le dossier du projet, ouvres-y ton agent, et dis-lui : lis AGENTS.md, puis demande-moi ce qui reste à
   remplir.
2. Garde tes clés hors de ce dossier, et interdis à ton agent de les lire, dans ses propres réglages. Au mieux, cela
   arrête son outil de lecture : un script qu'il lance, ou une recherche, peut les lire quand même.
",
];

/// La suite de [`RESTE`] avec une preuve : du code, sur GitHub.
const RESTE_POUR_DU_CODE: [&str; 2] = [
    "3. Before a first wave (a launch of Lydite), you need one real test, and a check that passes in a fresh copy of
   the repository, on Linux: what git does not track (.venv, node_modules) is not there. What the check creates
   goes in .gitignore.
4. STATE.md, DECISIONS.md and, later, MEMORY.md carry your words. If the repository is to be public, put them in
   .gitignore before the first commit.
5. Have your agent push the project to GitHub, then the file under .github, in a small pull request: GitHub runs
   the check there. Merge it before the first wave: with --pr, a wave starts from GitHub, not from your disk.
6. On GitHub, protect the main branch: require this check, and allow no bypass, since you are the administrator.
   GitHub then holds a merge while the check is red. This takes a public repository or a paid plan.
7. The profile, the wall and the launch: Lydite's README, \"Try it\". The wall closes the network and your home
   folder: your profile names the sites your check downloads from (reseau) and the folders of your tools (lecture).
   Lydite does not give AGENTS.md to the agents of a wave. With --split, nothing checks that your limits reach them:
   put those that matter in each task of a plan (--plan).
",
    "3. Avant une première vague (un lancement de Lydite), il faut un vrai test, et une preuve qui passe dans une copie
   neuve du dépôt, sous Linux : ce que git ne suit pas (.venv, node_modules) n'y est pas. Ce que la preuve crée va
   dans .gitignore.
4. ETAT.md, DECISIONS.md et, plus tard, MEMOIRE.md portent tes mots. Si le dépôt doit être public, mets-les dans
   .gitignore avant le premier commit.
5. Fais envoyer le projet sur GitHub par ton agent, puis le fichier de .github, par une petite demande de fusion :
   GitHub y joue la preuve. Fusionne-la avant la première vague : avec --pr, une vague part de GitHub, pas de ton
   disque.
6. Sur GitHub, protège la branche main : rends cette vérification obligatoire, et n'autorise aucun passe-droit, car
   tu es l'administrateur. GitHub retient alors une fusion tant que la vérification est rouge. Il faut un dépôt
   public, ou une offre payante.
7. Le profil, le mur et le lancement : le README de Lydite, « Try it ». Le mur ferme le réseau et ton dossier
   personnel : ton profil nomme les sites où ta preuve télécharge (reseau) et les dossiers de tes outils (lecture).
   Lydite ne donne pas AGENTS.md aux agents d'une vague. Avec --split, rien ne vérifie que tes limites leur arrivent :
   mets celles qui comptent dans chaque tâche d'un plan (--plan).
",
];

/// La suite de [`RESTE`] sans preuve : comment ajouter la vérification plus tard.
const SI_C_EST_DU_CODE: [&str; 2] = [
    "
If this is code on GitHub: once your check exists, this writes the file that makes GitHub run it on every pull
request. From the project folder:
lydite new . --keep --verify \"<the command that tests the project>\"
",
    "
Si c'est du code sur GitHub : quand ta preuve existera, cette ligne pose le fichier qui la fait rejouer par GitHub à
chaque demande de fusion. Depuis le dossier du projet :
lydite new . --lang fr --keep --verify \"<la commande qui teste le projet>\"
",
];

const GUIDE: [&str; 2] = [
    "
The guide, with checks to copy: https://github.com/aoricloud/lydite/blob/main/docs/new-project.md
",
    "
Le guide, avec des preuves à recopier (en anglais) :
https://github.com/aoricloud/lydite/blob/main/docs/new-project.md
",
];

/// `lydite new` : pose le kit, puis dit ce qui est posé, ce qui est gardé, et ce qui reste à la personne.
pub(crate) fn nouveau_cmd(demande: &Demande) -> Result<ExitCode, Refus> {
    let dit = poser(demande)?;
    ecrire_d_un_bloc(&mut io::stdout().lock(), dit.as_bytes())
}

/// Écrit les fichiers et rend ce que la commande en dit. Trois passes, pour ne rien poser à moitié : ce qui est déjà là
/// se regarde, puis les dossiers se créent, puis chaque fichier s'écrit.
fn poser(demande: &Demande) -> Result<String, Refus> {
    let langue = demande.langue as usize;
    let fichiers = if demande.preuve.is_some() { &KIT[..] } else { &KIT[..KIT.len() - 1] };
    let place = |nom: &str| demande.dossier.join(nom.replace('/', MAIN_SEPARATOR_STR));
    // Un fichier est déjà là s'il l'est dans une des deux langues : `ETAT.md` à côté de `STATE.md` ferait deux pages
    // d'état. Un lien ne se suit pas : même cassé, il est là.
    let deja_la = |fichier: &Fichier| {
        let noms = [fichier.place[langue], fichier.place[1 - langue]];
        noms.into_iter().find(|nom| place(nom).symlink_metadata().is_ok())
    };
    let vus: Vec<Option<&str>> = fichiers.iter().map(deja_la).collect();
    let gardes: Vec<&str> = vus.iter().copied().flatten().collect();
    if !gardes.is_empty() && !demande.garder {
        let preuve = format!("already in {}: {}", demande.dossier.display(), gardes.join(", "));
        let correction = "Nothing was written. To keep these files and write only the missing ones, add --keep. To \
                          start again, in the other language for example, move them elsewhere first: they may hold \
                          your own words.";
        return Err(Refus::new(Code::FichierDejaLa, preuve, correction));
    }
    // Une page d'état gardée dans l'autre langue se nomme telle qu'elle est, dans ce qui se pose comme à l'écran.
    let etat = vus[2].unwrap_or(KIT[2].place[langue]);
    let nommer = |texte: &str| texte.replace(KIT[2].place[langue], etat);
    let a_poser = || fichiers.iter().zip(&vus).filter(|(_, vu)| vu.is_none()).map(|(fichier, _)| fichier);
    for fichier in a_poser() {
        let chemin = place(fichier.place[langue]);
        let parent = chemin.parent().unwrap_or(&demande.dossier);
        fs::create_dir_all(parent).map_err(|e| ratee("creating the folder", parent, &e))?;
    }
    let nom = nom_du_projet(&demande.dossier).map(|nom| format!("nom = {nom}"));
    let nom = nom.as_deref().unwrap_or(NOM_A_DIRE[langue]);
    for fichier in a_poser() {
        let chemin = place(fichier.place[langue]);
        let texte = nommer(fichier.texte[langue]).replace(NOM_A_DIRE[langue], nom);
        let texte = remplir(&texte, langue, demande.preuve.as_deref());
        ecrire(&chemin, &texte).map_err(|e| ratee("writing", &chemin, &e))?;
    }

    let lignes: Vec<(&str, String, &str)> = fichiers
        .iter()
        .zip(&vus)
        .map(|(fichier, vu)| match vu {
            Some(nom) => (GARDE[langue], place(nom).display().to_string(), ""),
            None => (POSE[langue], place(fichier.place[langue]).display().to_string(), fichier.role[langue]),
        })
        .collect();
    let large = lignes.iter().map(|(_, chemin, _)| chemin.chars().count()).max().unwrap_or_default();
    let mut dit = String::new();
    for (mot, chemin, role) in lignes {
        dit += format!("{mot:<8} {chemin:<large$}  {role}").trim_end();
        dit.push('\n');
    }
    if let Some(preuve) = &demande.preuve {
        dit += &format!("{}{preuve}\n", PREUVE[langue]);
    }
    dit.push('\n');

    // Un fichier gardé peut ne pas mener aux autres, ou dire une autre preuve : la commande dit ce qui lui manque, et
    // ne l'y met pas. Un `CLAUDE.md` lié à `AGENTS.md`, ou son double, y mène déjà.
    let lire = |nom: &str| String::from_utf8_lossy(&fs::read(place(nom)).unwrap_or_default()).into_owned();
    let garde = |rang: usize| vus.get(rang).copied().flatten().map(|nom| (nom, lire(nom)));
    let mut ajouter = String::new();
    if garde(1).is_some_and(|(_, texte)| !texte.contains("AGENTS.md") && texte != lire("AGENTS.md")) {
        ajouter += MENER[langue];
    }
    if garde(0).is_some_and(|(_, texte)| !texte.contains(etat) || !texte.contains("DECISIONS.md")) {
        ajouter += &nommer(LIRE[langue]);
    }
    if let Some(preuve) = demande.preuve.as_deref() {
        let [dans, la_preuve] = PORTER[langue];
        // La preuve entière : entre accents graves, seule sur sa ligne, ou au bout d'une ligne après deux-points, comme
        // `run: cargo test`. Pas n'importe où : `npm ci && npm test` contient `npm test`, et c'est une autre preuve.
        let au_bout = format!(": {preuve}");
        let la_porte = |ligne: &str| ligne.trim() == preuve || ligne.trim_end().ends_with(&au_bout);
        for (nom, texte) in [garde(0), garde(5)].into_iter().flatten() {
            if !texte.contains(&format!("`{preuve}`")) && !texte.lines().any(la_porte) {
                ajouter += &format!("{dans}{nom}{la_preuve}{preuve}\n");
            }
        }
        // Une seule ligne `preuve` qui dise quelque chose, et celle-là : de deux, un lecteur ne prend aucune.
        let l_inscrit = |texte: &str| {
            let lignes = texte.trim_start_matches('\u{feff}').lines().filter_map(|ligne| ligne.split_once('='));
            let dites = lignes.filter(|(cle, _)| cle.trim() == "preuve").map(|(_, valeur)| valeur.trim());
            dites.filter(|valeur| !valeur.is_empty()).eq([preuve])
        };
        if garde(4).is_some_and(|(_, texte)| !l_inscrit(&texte)) {
            ajouter += &format!("{}{preuve}\n", INSCRIRE[langue]);
        }
    }
    if !ajouter.is_empty() {
        dit += &format!("{}{ajouter}\n", AJOUTER[langue]);
    }
    let suite = if demande.preuve.is_some() { RESTE_POUR_DU_CODE } else { SI_C_EST_DU_CODE };
    Ok(dit + &nommer(&[RESTE[langue], suite[langue], GUIDE[langue]].concat()))
}

/// Le nom du projet : celui de son dossier, qui existe déjà. Rien s'il n'en a pas (la racine d'un disque) ou s'il ne
/// tient pas en clair sur une ligne : il ferait une ligne de plus dans la fiche.
fn nom_du_projet(dossier: &Path) -> Option<String> {
    // `.` et `..` n'ont pas de nom par eux-mêmes.
    let entier = fs::canonicalize(dossier).unwrap_or_default();
    let nom = dossier.file_name().or(entier.file_name())?.to_str()?;
    // Les caractères que `docs/project-card.md` demande à un lecteur de masquer.
    let cache = |c| a_ecrire(c) || matches!(c, '\u{61C}' | '\u{200E}' | '\u{200F}' | '\u{2028}' | '\u{2029}');
    (!nom.trim().is_empty() && !nom.contains(cache)).then(|| nom.to_string())
}

/// Le texte d'un fichier du kit, la preuve à la place de son crochet : entre accents graves dans `AGENTS.md`, telle
/// quelle dans la fiche, dont la ligne n'est plus un commentaire, et dans la vérification, où le bloc littéral de YAML
/// n'a besoin d'aucun échappement.
fn remplir(texte: &str, langue: usize, preuve: Option<&str>) -> String {
    let Some(preuve) = preuve else { return texte.to_string() };
    texte
        .replace(CROCHET_DES_CONSIGNES[langue], &format!("`{preuve}`"))
        .replace(&format!("# preuve = {}", CROCHET_DE_LA_VERIFICATION[langue]), &format!("preuve = {preuve}"))
        .replace(CROCHET_DE_LA_VERIFICATION[langue], preuve)
}

/// Écrit un fichier neuf : `create_new` n'en remplace aucun, même paru depuis le premier regard, et ne suit aucun lien.
fn ecrire(chemin: &Path, texte: &str) -> io::Result<()> {
    ecrire_ou_effacer(fs::File::create_new(chemin)?, chemin, texte)
}

/// Écrit le texte dans le fichier tout juste créé à `chemin`. À moitié écrit (un disque plein), il s'efface : `--keep`
/// le prendrait pour un fichier de la personne.
fn ecrire_ou_effacer(mut fichier: impl Write, chemin: &Path, texte: &str) -> io::Result<()> {
    let ecrit = fichier.write_all(texte.as_bytes());
    drop(fichier);
    ecrit.inspect_err(|_| {
        let _ = fs::remove_file(chemin);
    })
}

/// Le refus 6006 de cette commande : un dossier ou un fichier qui ne s'écrit pas.
fn ratee(geste: &str, chemin: &Path, e: &io::Error) -> Refus {
    let correction = "Fix what the error names, or give another folder, then run it again with --keep: what is already \
                      written stays.";
    Refus::new(Code::EntreeSortie, format!("{geste} {}: {e}", chemin.display()), correction)
}

#[cfg(test)]
mod tests;
