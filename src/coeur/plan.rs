//! Le plan : ce que `lydite lancer <profil> --plan <fichier>` lit avant d'ouvrir la vague, ce qu'une main écrit quand
//! elle découpe un objectif, et ce que `lydite plan [--decoupe] <fichier>` lit sans rien lancer.
//!
//! ```text
//! plan 1
//! objectif : <une ligne>
//! preuve : <commande de la vague>
//! report : <scan id> <finding id>
//! forme : <commande de mise en forme>
//!
//! tache <id>
//! depend : <id> <id>
//! preuve : <commande de la tâche>
//! modele : <modèle de la première tentative>
//! relance : <modèle de la seconde>
//! effort : <niveau des deux tentatives>
//! fichiers : <chemin> <dossier>/
//! critique : oui
//! sha256 : <fichier> : <empreinte>
//! red : <fichier> <fichier lu par le test>
//! place : <fichier> : <empreinte>
//!     <objectif de la tâche, en lignes indentées>
//! ```
//!
//! Le texte :
//!
//! - 1 Mo au plus ([`TAILLE_MAX`] octets), pesé avant d'être lu ;
//! - de l'UTF-8, un BOM de tête toléré. Un plan en UTF-16 (ce qu'écrit `>` sous PowerShell 5.1 : il commence par
//!   `FF FE`, ou `FE FF`) et tout octet hors de l'UTF-8 sont refusés en 6017 ; la correction donne la commande qui
//!   réécrit le fichier, `(Get-Content <fichier>) | Set-Content -Encoding utf8 <fichier>` ;
//! - les lignes se coupent sur `\n`, un `\r` final ôté : un plan en CRLF se lit ;
//! - la première ligne est `plan 1`, lue avant tout le reste ; une autre est refusée en 6016 ;
//! - ensuite, en colonne 0, une ligne est vide (ou faite de blancs), `tache <id>`, ou `<clé> : <valeur>`, les blancs
//!   ôtés autour du `:` ; une ligne indentée (espaces ou tabulations) est l'objectif de la tâche en cours. Il n'y a ni
//!   commentaire ni continuation de ligne.
//!
//! Les clés sont fermées, et chacune se donne une fois au plus, hors `exact`, `sha256`, `red` et `place` :
//!
//! - dans l'en-tête, avant la première tâche : `objectif` et `preuve`, obligatoires l'une et l'autre, puis `report`
//!   et `forme`, facultatives (voir plus bas) ;
//! - sous `tache <id>`, avant l'objectif, toutes facultatives : `depend`, des ids séparés par des blancs (aucun, si
//!   elle est vide) ; `preuve`, que ne porte aucune tâche d'un plan découpé ; `modele` et `relance`, les modèles de la
//!   première tentative de la tâche et de sa relance, en `[a-z0-9.-]` sans `-` de tête, comme au profil, dont ils
//!   prennent la place ; `effort`, l'effort de Claude Code des deux tentatives de la tâche, un de `low`, `medium`,
//!   `high`, `xhigh`, `max`, qui prend la place des clés `effort` et `effort_relance` du profil, et que le profil doit
//!   permettre (`efforts_permis`, refus 6033 au lancement) ; `fichiers`, les chemins que la tâche peut changer,
//!   séparés par des blancs ; `critique`, de seule valeur `oui`, pour une tâche dont le travail va à la relecture ;
//!   `exact`, `sha256`, `red` et `place`, qui se répètent, une ligne par fichier (voir plus bas).
//!
//! Un plan écrit à la main dont une ligne `fichiers`, `exact`, `sha256` ou `red` nomme un fichier que Lydite protège de
//! toute main est refusé en 6024 ([`sans_protege`]) ; un dossier qui n'en fait que contenir se lit. Un plan découpé ne
//! s'y juge pas : il se lit, puis `decouper_cmd` le rend à l'humain.
//!
//! Les quatre clés de tâche qui se répètent :
//!
//! - `exact : <fichier> : <texte>` exige ce texte dans ce fichier, octet pour octet. Le fichier est un chemin de
//!   fichier comme dans `fichiers`, que les `fichiers` de la tâche couvrent quand elle en a ; le texte n'est pas vide,
//!   et garde ses blancs et ses ` : `. Une valeur qui n'a pas cette forme, un chemin hors de la forme, ou un fichier
//!   que les `fichiers` ne couvrent pas est refusé en 6024 ;
//! - `sha256 : <fichier> : <empreinte>` épingle un fichier entier par son SHA-256. La lecture ne calcule rien et
//!   n'ouvre aucun fichier. Le fichier est un chemin de fichier comme dans `fichiers` (sans blanc, sans caractère de
//!   contrôle, sans `/` final : un dossier ne s'épingle pas), que les `fichiers` de la tâche couvrent quand elle en
//!   a ; l'empreinte est faite de 64 hexadécimaux minuscules. Un fichier n'est épinglé qu'une fois par tâche, et n'a
//!   qu'une empreinte dans tout le plan (la même sous deux tâches se lit). Refusés : en 6024, une valeur qui n'est pas
//!   `<fichier> : <empreinte>` (une empreinte vide comprise), un chemin hors de la forme, avec un blanc ou un
//!   caractère de contrôle, ou fini par `/`, et un fichier que les `fichiers` ne couvrent pas ; en 6018, une empreinte
//!   qui n'est pas de 64 hexadécimaux minuscules, un fichier épinglé deux fois dans la tâche, et un fichier épinglé
//!   sous deux empreintes par deux tâches (refus à la fin de la lecture, sur la seconde ligne) ; en 6021, une valeur
//!   blanche ;
//! - `red : <fichier> [<fichier>…]` est un essai : le fichier du test que Lydite rejouera seul sur la base, puis,
//!   séparés par des blancs, les fichiers qu'il lit et que la tâche change (sa donnée, par exemple) ; `red : declared`
//!   dit que le plan ne le connaît pas, et que la main le nommera elle-même à la fin de sa réponse (une tâche suivante
//!   le vérifie). La lecture ne calcule rien et n'ouvre aucun fichier. `red` se répète, une ligne par essai : chaque
//!   fichier est un chemin de fichier comme dans `fichiers` (sans virgule, sans caractère de contrôle, sans `/`
//!   final : un dossier ne se nomme pas), que les `fichiers` de la tâche couvrent quand elle en a. Un essai, le premier
//!   fichier de sa ligne, ne se nomme qu'une fois dans les lignes d'une tâche ; un fichier que plusieurs essais lisent
//!   se nomme sur la ligne de chacun. `red : declared` est seule dans sa tâche, et seule sur sa ligne. Refusés : en
//!   6024, un chemin hors de la forme, avec une virgule ou un caractère de contrôle, ou fini par `/`, et un fichier que
//!   les `fichiers` ne couvrent pas (refus à la fin de la lecture, sur la ligne du fichier) ; en 6018, un essai nommé
//!   deux fois dans la tâche, un fichier nommé deux fois sur sa ligne, `declared` avec une autre ligne `red` (sur la
//!   seconde ligne) ou avec un fichier sur sa ligne ; en 6021, une valeur blanche. Un fichier nommé `declared` ne se
//!   nomme donc pas ;
//! - `place : <fichier> : <empreinte>` dit un fichier que Lydite pose lui-même, sans main, dans le bac de la
//!   tâche, avant chaque tentative et avant le bail (`Vague::poser_les_fichiers`, src/conduite/lancer.rs) : le plan le
//!   fournit à l'octet, et la clé en garde l'empreinte. Le fichier est un chemin de fichier
//!   comme dans `fichiers` (sans blanc, sans virgule, sans caractère de contrôle, sans `/` final),
//!   que les `fichiers` de la tâche couvrent quand elle en a ; jamais sous `.github/` (en toute casse), ni dans un
//!   dossier `.git` ou `.claude` (en toute casse), ni un fichier protégé d'office (`AGENTS.md`, `.agents/skills/`...,
//!   voir `profil::PROTEGES_D_OFFICE`) : ce que la forge et le gel refusent déjà à une main.
//!   L'empreinte est faite de 64 hexadécimaux minuscules. Un fichier posé est aussi une épingle `sha256` de
//!   sa tâche, de cette empreinte (`Tache::empreintes`) : le contrôle de `sha256` le garde ensuite, et un fichier n'a
//!   qu'une empreinte dans tout le plan, entre `place` et `sha256` comme entre deux `place`. La lecture du plan ne
//!   calcule rien et n'ouvre aucun fichier. Refusés : en 6024, un chemin hors de la forme, dans un lieu refusé ou que
//!   les `fichiers` ne couvrent pas (refus à la fin de la lecture, sur la ligne du fichier), ou une valeur qui n'est
//!   pas `<fichier> : <empreinte>` ; en 6018, une empreinte qui n'est pas de 64 hexadécimaux minuscules, un fichier
//!   déjà épinglé ou posé dans la tâche, un fichier sous deux empreintes dans le plan, et toute ligne `place` d'un
//!   plan découpé (`Mode::Decoupe` : un plan écrit par une main ne fait jamais écrire Lydite) ; en 6021, une valeur
//!   blanche. Le contenu n'est pas dans le plan : c'est le fichier de même chemin sous le dossier
//!   `<fichier du plan>.files/`, voisin du plan, que `lancer --plan` et `lydite plan` lisent après le plan
//!   (`lire_plan`, dans `commande.rs`) ; refus 6036 si ce fichier manque, n'est pas un fichier ordinaire (un lien
//!   symbolique, un dossier), pèse plus de 4 Mio, ou n'a pas l'empreinte du plan, et si le plan pose plus de 64
//!   fichiers.
//!
//! La clé d'en-tête `report : <scan id> <finding id>` dit l'origine d'un plan né d'un rapport de hermes-security
//! (`constats::plan_de` l'écrit) : le scan, `scan_` et 24 hexadécimaux minuscules, une espace, puis le constat, `hsf_`
//! ou `cand_` et 24 hexadécimaux minuscules, et rien d'autre. Le plan la porte (`Plan::rapport`). Refusés : en 6018,
//! une valeur hors de cette forme, `report` dans un plan découpé, une ligne `place` (un plan né d'un rapport ne fait
//! jamais écrire Lydite : le refus cite la ligne `place`), une tâche sans ligne `red` (le rouge d'abord est exigé
//! pour un rapport : le refus cite la ligne `tache`), et une tâche sans `critique : oui` (sans relecture, une vague
//! née d'un rapport ne se relit pas, et sa relance de CI perdrait son origine : chaque tâche est critique, et le refus
//! cite la ligne `tache`) ; en 6021, une valeur blanche.
//!
//! La clé d'en-tête `forme : <commande>` (par exemple `forme : cargo fmt`) nomme une commande de mise en forme, que
//! Lydite joue lui-même dans le bac de chaque main de tâche, la main finie, juste avant de rejouer la preuve, et de la
//! même façon qu'elle (`tentative::tenter`) : la preuve garde son contrôle de forme, et c'est elle qui juge. Le plan la
//! porte (`Plan::forme`) ; les plans que Lydite construit lui-même (copies, découpeur, relecteur) n'en ont pas, la
//! correction d'une relecture et la relance d'une CI rouge reprennent celle du plan. Refusés : en 6018, `forme` dans
//! un plan découpé (une main qui découpe ne choisit pas une commande que Lydite joue) ; en 6021, une valeur blanche.
//!
//! Ce que le plan dit :
//!
//! - l'objectif d'une tâche est ses lignes indentées : l'indentation commune ôtée, les lignes vides du milieu gardées,
//!   celles du début et de la fin ôtées. Une tâche en a un ;
//! - un id est un mot de lettres et de chiffres ASCII, de `-` et de `_`, unique dans le plan. `depend` nomme les ids
//!   d'autres tâches, placées avant ou après : jamais la tâche elle-même, jamais en cycle ;
//! - une tâche joue sa preuve, à défaut celle de la vague. Dans un plan découpé, aucune n'a la sienne : toutes jouent
//!   la preuve de la vague, que seul l'humain donne, car la commande d'une tâche se rejoue hors du mur, avec les droits
//!   de l'humain. Les tâches sont les mains 1 à n, dans l'ordre du fichier : au plus [`NOMBRE_MAX`], car chacune est
//!   une main du fil, que son lecteur borne à 10 000 ;
//! - un chemin de `fichiers` est relatif à la racine du dépôt et s'écrit comme git l'écrit : des noms séparés par `/`,
//!   sans `/` ni lettre de lecteur en tête, sans barre inverse, sans nom vide, `.` ou `..`, et sans nom `.git` ou
//!   `.claude` (en toute casse, et avec les points et les blancs de fin que Windows ôte). Un dossier finit par `/` et
//!   couvre ce qu'il contient ([`couvre`]) ; un dossier de la base écrit sans ce `/` ne couvre aucun fichier dessous,
//!   et est refusé en 6024. Les chemins se comparent exactement, octet à octet, sensibles à la casse, sous Windows
//!   comme ailleurs ; un chemin n'a pas de blanc, et son dossier le couvre. Sans `fichiers`, rien ne borne la tâche.
//!   Dans un plan découpé, la ligne en nomme [`FICHIERS_MAX`] au plus : le passage en série qui suit compare deux à
//!   deux les chemins de deux tâches ;
//! - deux tâches qui pourraient tourner ensemble (aucune ne dépend de l'autre, même de loin) et qui partagent un chemin
//!   (l'un des leurs couvre l'autre) passent en série, sans refus : Kraken ajoute au `depend` de l'une l'id de l'autre,
//!   en suivant un ordre topologique du plan, les dépendances d'abord, puis l'ordre du fichier. Toutes les dépendances
//!   ajoutées vont donc dans le même sens, et aucune ne fait de cycle ; [`Plan::lire_en`] les rend, et `lydite plan`
//!   les dit.
//!
//! Un plan se lit selon son mode ([`Mode`]). Écrit à la main (`--plan`), ses clés de tâche sont facultatives ; pour un
//! profil de la sorte `commande` (`Mode::Commande`), il se lit de même, sauf que `modele` et `relance` s'y écrivent en
//! `[A-Za-z0-9._:/-]`, sans `-` de tête, comme au profil (le refus 6018 le dit dans cette écriture). Découpé
//! par une main, il a 12 tâches au plus, chacune a `fichiers` (100 chemins au plus) et `modele`, et aucune n'a de
//! `preuve` ; un fichier protégé de toute main ne l'y fait pas refuser. Au rejeu d'un découpage, Kraken juge de plus
//! son en-tête, qui porte l'objectif et la preuve de l'humain tels quels, et la casse de chaque chemin, celle que git
//! lui connaît dans l'arbre de la base : sous une autre, un chemin ferait rater le gel à tort.
//!
//! Chaque refus enseigne, et nomme le numéro et le texte de la ligne qu'il vise (hors un plan trop lourd, un en-tête
//! incomplet et un plan sans tâche, qui n'en visent aucune). Tous tombent avant l'ouverture de la vague, au bloc 6000
//! (`lancer.`), comme la base rouge (6022), que la vague éprouve et non la lecture :
//!
//! - 6016 : la première ligne n'est pas `plan 1` ;
//! - 6017 : de l'UTF-16, ou un octet hors de l'UTF-8 (son rang) ;
//! - 6018 : une ligne hors de la forme (colonne 0 inconnue, clé inconnue, redite ou hors de sa place, ligne indentée
//!   hors tâche), une valeur hors de son domaine (`modele`, `relance`, `effort`, `critique`), ou une 10 001e tâche ;
//! - 6019 : un id qui n'est pas un mot de cette grammaire, ou redit ;
//! - 6020 : une dépendance inconnue ou à soi, ou un cycle, que le refus nomme et dont il cite la première ligne
//!   `depend` ;
//! - 6021 : un objectif ou une preuve blancs ou absents, une autre clé blanche (hors `depend`), un plan sans tâche, une
//!   tâche sans objectif ;
//! - 6024 : un chemin de `fichiers` hors de cette forme, ou qui porte une virgule, ou, au rejeu d'un découpage, sous
//!   une autre casse que dans la base, que la correction donne ; ou une entrée qui nomme un dossier de la base sans son
//!   `/` final, que les `fichiers` de la même tâche ne nomment pas aussi avec (au rejeu d'un découpage, ligne à ligne ;
//!   pour `--plan` et `lydite rehearse`, [`dossiers_sans_barre`], avant tout bac) : la correction donne l'écriture
//!   juste, `src/`. Un nom que la base n'a pas reste permis : il est neuf. Ou encore, dans un plan écrit à la main, une
//!   ligne `fichiers`, `exact`, `sha256`, `red` ou `place` qui nomme un fichier protégé de toute main ;
//! - 6025 : un plan de plus de 1 Mo ; un plan découpé de plus de 12 tâches, ou dont une tâche n'a pas `fichiers` ou
//!   `modele`, porte une `preuve`, ou nomme plus de 100 chemins dans `fichiers` ;
//! - 6026 : au rejeu d'un découpage, un en-tête autre que celui que Kraken a demandé ;
//! - 6036 : le contenu d'un fichier que le plan pose, que `lire_plan` lit après le plan et non cette lecture.
//!
//! Aucune entrée ne fait paniquer la lecture : un plan est une frontière de confiance, et le lire strictement est ce
//! qui la garde.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::fmt::{self, Display};
use std::iter;
use std::str;

use crate::coeur::constats;
use crate::coeur::erreur::{Code, Refus};
use crate::coeur::fil::NOMBRE_MAX;
use crate::coeur::profil::{EFFORTS, ecriture_du_modele, nom_de_modele, protege_d_office};
use crate::coeur::texte;

/// Ce qu'un plan pèse au plus : 1 Mo.
pub(crate) const TAILLE_MAX: usize = 1_000_000;

/// Les tâches d'un plan découpé, au plus.
const DECOUPEES_MAX: usize = 12;

/// Les chemins de la ligne `fichiers` d'une tâche d'un plan découpé, au plus : le passage en série compare deux à deux
/// les chemins de deux tâches, et le coût croît avec le produit de leurs nombres.
pub(crate) const FICHIERS_MAX: usize = 100;

/// Les clés de l'en-tête, puis celles d'une tâche.
const CLES_ENTETE: [&str; 4] = ["objectif", "preuve", "report", "forme"];
const CLES_TACHE: [&str; 11] =
    ["depend", "preuve", "modele", "relance", "effort", "fichiers", "critique", "exact", "sha256", "red", "place"];

/// Les caractères d'une ligne qu'une preuve cite : au-delà, la citation est coupée.
const CITE_MAX: usize = 200;

/// La correction d'un plan qui n'est pas de l'UTF-8.
const REECRIRE: &str = concat!(
    "Réécris le plan en UTF-8 : sous PowerShell, `(Get-Content <fichier>) | Set-Content -Encoding utf8 <fichier>` ; ",
    "ailleurs, enregistre-le en UTF-8 depuis ton éditeur."
);

/// La correction d'une ligne hors de la forme du plan.
const FORME: &str = concat!(
    "Une ligne de plan est vide, `tache <id>`, `<clé> : <valeur>`, ou indentée (l'objectif de la tâche qui la ",
    "précède). Avant la première tâche, les clés sont `objectif`, `preuve`, `report` et `forme` ; sous `tache <id>`, ",
    "`depend`, ",
    "`preuve`, ",
    "`modele`, `relance`, `effort`, `fichiers`, `critique`, `exact`, `sha256`, `red` et `place` (les quatre dernières ",
    "peuvent se répéter), puis l'objectif en lignes indentées ; chaque autre clé une fois."
);

/// La correction d'une ligne `exact` hors de sa forme.
const EXACT: &str = concat!(
    "Écris `exact : <fichier> : <texte>` : le fichier comme dans `fichiers` (un chemin relatif à la racine du dépôt, ",
    "couvert par les `fichiers` de la tâche), puis ` : `, puis le texte, non vide, qui doit y paraître tel quel."
);

/// La correction d'une ligne `sha256` hors de sa forme.
const SHA256: &str = concat!(
    "Write `sha256 : <file> : <hash>`: the file as in `fichiers`, not a folder and with no blank, covered by the ",
    "task's `fichiers`; then its SHA-256, 64 lowercase hexadecimal digits; each file once per task, and one hash per ",
    "file in the whole plan."
);

/// La correction d'une ligne `red` hors de sa forme.
const ROUGE: &str = concat!(
    "Write one `red : <file>` line for each test that Lydite replays alone on the base, with what this test reads on ",
    "the same line, separated by blanks (files as in `fichiers`, covered by them, not folders): a test is named on ",
    "one line only, and a file that several tests read goes on each of theirs. Or write one line `red : declared` if ",
    "the hand names its test."
);

/// La correction d'une ligne `place` refusée.
const PLACE: &str = concat!(
    "Write `place : <file> : <sha256>`: a file as in `fichiers`, covered by them, outside `.github/`, `.git` and ",
    "`.claude`, and not one that Lydite always protects from a hand (`AGENTS.md`, `.agents/skills/`: the README has ",
    "the list); its content is the file of the same path under the folder `<plan file>.files/`, next to the plan."
);

/// La correction d'une ligne qui nomme un fichier que Lydite protège de toute main ([`sans_protege`]).
const PROTEGE: &str = concat!(
    "Take it out of the plan: no hand may change it (7018). Change it outside a wave, with the agent you work with, ",
    "in a pull request that a person reads. The README has the list of these names. A folder that only contains one ",
    "can stay in `fichiers`, with its final `/`, such as `docs/`."
);

/// La correction d'une ligne qui nomme, sans sa barre finale, un dossier qui mène à un nom protégé : `.agents`.
fn dossier_a_sa_barre(chemin: &str) -> String {
    format!(
        "For the folder, write {} in `fichiers`, with its final `/`: a hand may change there what Lydite does not \
         protect. For a file of this name, take it out of the plan: no hand may change it (7018).",
        cite(&format!("{chemin}/"))
    )
}

/// La correction d'une ligne `report` refusée.
const REPORT: &str = concat!(
    "Write `report : <scan id> <finding id>`: `scan_` and 24 lowercase hexadecimal digits, one space, then `hsf_` or ",
    "`cand_` and 24 lowercase hexadecimal digits, and nothing else; a plan that carries it places no file (no `place` ",
    "line) and gives every task a `red` line and `critique : oui`."
);

/// La correction d'une ligne `forme` dans un plan découpé.
const SANS_FORME: &str = concat!(
    "Remove the `forme` line: only the human names, in a plan written by hand, the formatting command that Lydite ",
    "runs in each hand's sandbox."
);

/// La valeur de `red` qui dit que le plan ne connaît pas le fichier du test.
pub(crate) const DECLARE: &str = "declared";

/// La correction d'un modèle hors de son domaine.
const MODELE: &str = concat!(
    "Écris un modèle en [a-z0-9.-], qui ne commence pas par `-`, comme au profil : un alias (haiku, sonnet, opus) ou ",
    "un nom complet (claude-sonnet-5-5)."
);

/// La correction d'un modèle hors de son domaine, pour un plan écrit pour un profil de la sorte `commande`.
const MODELE_DE_COMMANDE: &str =
    "Write the model as its provider names it, in [A-Za-z0-9._:/-], without a leading `-`, as in the profile.";

/// La correction d'un effort hors de son domaine.
const EFFORT: &str = "Écris un effort parmi low, medium, high, xhigh et max, ou retire la ligne : la tâche prend alors \
                      ceux du profil.";

/// La correction d'un chemin de `fichiers` hors de la forme.
const CHEMIN: &str = concat!(
    "Écris dans `fichiers` des chemins relatifs à la racine du dépôt, tels que git les écrit : des noms séparés par ",
    "`/`, sans `.` ni `..`, hors de `.git/` et de `.claude/` ; un dossier finit par `/` et couvre ce qu'il contient."
);

/// La correction d'une tâche de plan découpé sans ses clés.
const DECOUPEE: &str = concat!(
    "Donne à chaque tâche d'un plan découpé, sous sa ligne `tache <id>`, `fichiers : <chemin> …` (les chemins qu'elle ",
    "peut changer, un dossier fini par `/`) et `modele : <alias>` (haiku ou sonnet pour l'essentiel, opus pour une ",
    "tâche critique)."
);

/// La correction d'une tâche de plan découpé qui porte une `preuve`.
const SANS_PREUVE: &str = concat!(
    "Retire la ligne `preuve` de la tâche : une tâche d'un plan découpé joue la preuve de la vague, que seul l'humain ",
    "donne."
);

/// La correction d'un id de tâche faux.
const IDENTIFIANT: &str = concat!(
    "Écris `tache <id>` avec un id d'un seul mot, unique dans le plan : lettres et chiffres ASCII, `-` et `_` ",
    "(par exemple `fil-v2`)."
);

/// Un plan : l'objectif de la vague, sa preuve, et ses tâches dans l'ordre du fichier (les mains 1 à n).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Plan {
    pub(crate) objectif: String,
    /// La preuve de la vague, rejouée sur sa branche après chaque fusion. `None` pour des copies : sans elle, rien ne
    /// s'assemble.
    pub(crate) preuve: Option<String>,
    /// L'origine d'un plan né d'un rapport de hermes-security : le scan, puis le constat, ceux de la ligne `report`.
    /// `None` sans elle, pour des copies comme pour un plan écrit à la main.
    pub(crate) rapport: Option<(String, String)>,
    /// La commande de mise en forme de la ligne `forme`, que Lydite joue lui-même dans le bac de chaque main de tâche,
    /// après la main et avant de rejouer la preuve. `None` sans elle, pour des copies, le découpeur et le relecteur.
    pub(crate) forme: Option<String>,
    pub(crate) taches: Vec<Tache>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Tache {
    pub(crate) id: String,
    /// Les ids des tâches qui doivent être assemblées avant qu'elle parte : ceux de sa ligne `depend`, puis ceux que
    /// Kraken ajoute pour faire passer en série les tâches qui partagent un chemin.
    pub(crate) depend: Vec<String>,
    /// Sa preuve ; à défaut, la tâche joue celle de la vague. Une tâche lue dans un plan découpé n'en a jamais.
    pub(crate) preuve: Option<String>,
    pub(crate) objectif: String,
    /// Le modèle de sa première tentative, puis celui de sa relance ; à défaut, ceux du profil.
    pub(crate) modele: Option<String>,
    pub(crate) relance: Option<String>,
    /// L'effort de ses deux tentatives ; à défaut, ceux du profil.
    pub(crate) effort: Option<String>,
    /// Les chemins qu'elle peut changer, tels que le plan les écrit, un dossier fini par `/` ; `None` : rien ne la
    /// borne.
    pub(crate) fichiers: Option<Vec<String>>,
    /// Les textes que le plan exige dans ses fichiers, octet pour octet : un couple (fichier, texte) par ligne `exact`.
    pub(crate) exacts: Vec<(String, String)>,
    /// Les fichiers que le plan épingle par leur SHA-256 : un couple (fichier, empreinte) par ligne `sha256`, dans
    /// l'ordre du plan. La lecture ne calcule rien : l'empreinte est celle que le plan écrit.
    pub(crate) empreintes: Vec<(String, String)>,
    /// Les preuves propres que son départ tient déjà : un couple (tâche, commande) par preuve que Lydite rejouera après
    /// sa fusion, parce qu'une tâche déjà entrée la porte. Aucune lecture de plan ne la remplit : seuls les plans que
    /// Lydite bâtit lui-même (la relance de la CI, la correction) la posent.
    pub(crate) tenues: Vec<(String, String)>,
    /// Les fichiers que Lydite pose lui-même : un couple (fichier, empreinte) par ligne `place`, dans l'ordre du plan.
    /// Chacun est aussi une épingle de `empreintes`. La lecture n'ouvre aucun fichier ; une copie de `Plan::copies`
    /// n'en a aucun.
    pub(crate) poses: Vec<(String, String)>,
    /// Le test qui doit rougir sur la base : `None` sans ligne `red`. La lecture ne calcule rien et n'ouvre aucun
    /// fichier. Une copie de `Plan::copies` n'en a aucun.
    pub(crate) rouge: Option<Rouge>,
    /// Son travail va à la relecture.
    pub(crate) critique: bool,
}

/// Ce que les lignes `red` d'une tâche disent du test qui rougit sur la base.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Rouge {
    /// Les essais que Lydite rejouera sur la base, dans l'ordre du plan : une chaîne par ligne `red`, ses fichiers
    /// (le test, puis ce qu'il lit) séparés par une espace.
    Nommes(Vec<String>),
    /// Le plan ne connaît pas le fichier : la main le nommera elle-même à la fin de sa réponse.
    Declare,
}

impl Rouge {
    /// Les fichiers des essais nommés, dans l'ordre de leurs lignes, chacun une fois : plusieurs essais peuvent lire le
    /// même. Aucun sous `declared`.
    pub(crate) fn fichiers(&self) -> Vec<&str> {
        let Rouge::Nommes(essais) = self else { return Vec::new() };
        let mut fichiers: Vec<&str> = Vec::new();
        for fichier in essais.iter().flat_map(|essai| essai.split(' ')) {
            if !fichiers.contains(&fichier) {
                fichiers.push(fichier);
            }
        }
        fichiers
    }
}

/// Le mode d'une lecture : qui a écrit le plan, et ce que Kraken sait de ce qu'il devait être.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Mode<'d> {
    /// Écrit à la main, et donné par `--plan` ou par `lydite plan` : ses clés de tâche sont facultatives.
    Main,
    /// Écrit à la main pour un profil de la sorte `commande` : comme [`Mode::Main`] partout, sauf pour l'écriture d'un
    /// modèle, que le fournisseur donne en `[A-Za-z0-9._:/-]`.
    Commande,
    /// Découpé par une main : 12 tâches au plus, `fichiers` (100 chemins au plus) et `modele` sur chacune, et aucune
    /// `preuve` de tâche. Avec la demande de Kraken, au rejeu du découpage, de plus l'en-tête demandé (6026) et la
    /// casse de la base (6024) ; sans elle, pour `lydite plan --decoupe`, seulement ce qui ne demande pas de contexte.
    /// Ni l'un ni l'autre ne refuse un fichier protégé de toute main ([`sans_protege`]) : `decouper_cmd` relit le plan
    /// pris en [`Mode::Main`], qui le refuse.
    Decoupe(Option<&'d Demande<'d>>),
}

impl Mode<'_> {
    /// Le plan est écrit pour un profil de la sorte `commande` : ses modèles s'écrivent en `[A-Za-z0-9._:/-]`.
    fn commande(self) -> bool {
        matches!(self, Mode::Commande)
    }
}

/// Ce que Kraken a demandé au découpeur, et l'arbre de la base : de quoi juger un plan découpé au rejeu.
#[derive(Debug)]
pub(crate) struct Demande<'d> {
    /// L'objectif et la preuve de l'humain, tels quels : l'en-tête du plan doit les porter, aux blancs du bord près.
    pub(crate) objectif: &'d str,
    pub(crate) preuve: &'d str,
    /// Les chemins de l'arbre de la base, tels que git les rend depuis la racine du dépôt, même lancé d'un sous-dossier
    /// (`git ls-tree -r -z --name-only --full-tree <base>`).
    pub(crate) chemins: &'d [String],
}

/// Une dépendance que Kraken ajoute : la tâche `tache` attend `attend`, car elles partagent `chemin`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Attente {
    pub(crate) tache: String,
    pub(crate) attend: String,
    pub(crate) chemin: String,
}

/// `<id> attend <id> : elles partagent <chemin>`, ce que `lydite plan` écrit. Le chemin vient d'un fichier : ses
/// caractères de contrôle s'écrivent (`\u{1b}`), pour ne pas piéger un terminal.
impl fmt::Display for Attente {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} attend {} : elles partagent {}", self.tache, self.attend, texte::en_ligne(&self.chemin))
    }
}

/// Ce que dit l'objectif d'un plan que Lydite découpe d'une issue, avant son numéro.
pub(crate) const D_UNE_ISSUE: &str = "Issue #";

impl Plan {
    /// Lydite a découpé ce plan d'une issue, d'après son objectif : [`D_UNE_ISSUE`], un numéro, et rien d'autre. Un
    /// objectif changé à la main ne le dit plus.
    pub(crate) fn d_une_issue(&self) -> bool {
        let numero = self.objectif.strip_prefix(D_UNE_ISSUE);
        numero.is_some_and(|numero| !numero.is_empty() && numero.bytes().all(|octet| octet.is_ascii_digit()))
    }

    /// Lit un plan écrit à la main, comme `--plan` le lit : [`Plan::lire_en`] en mode [`Mode::Main`], sans la liste des
    /// dépendances ajoutées, que le `depend` de leur tâche garde. Les tests s'en servent ; Kraken, de `lire_en`.
    #[cfg(test)]
    pub(crate) fn lire(octets: &[u8]) -> Result<Plan, Refus> {
        Plan::lire_en(octets, Mode::Main).map(|(plan, _)| plan)
    }

    /// Lit un plan dans ses octets, selon son mode : le plan et les dépendances que Kraken y ajoute (aussi dans le
    /// `depend` de leur tâche), ou le refus de la première faute, de 6016 à 6021 ou de 6024 à 6026 (voir l'en-tête du
    /// module pour l'ordre et la grammaire). Aucune entrée ne fait paniquer la lecture.
    pub(crate) fn lire_en(octets: &[u8], mode: Mode<'_>) -> Result<(Plan, Vec<Attente>), Refus> {
        if octets.len() > TAILLE_MAX {
            let preuve = format!("le plan dépasse 1 Mo : plus de {TAILLE_MAX} octets");
            let correction = "Allège le plan sous 1 Mo : raccourcis les objectifs de ses tâches, ou répartis-les en \
                              plusieurs plans.";
            return Err(Refus::new(Code::PlanBorne, preuve, correction));
        }
        let texte = en_utf8(octets)?;
        let coupees = texte.split('\n').map(|ligne| ligne.strip_suffix('\r').unwrap_or(ligne));
        let mut lignes = (1..).zip(coupees).map(|(numero, texte)| Ligne { numero, texte });
        let premiere = lignes.next().unwrap_or(Ligne { numero: 1, texte: "" });
        if premiere.texte != "plan 1" {
            let correction =
                "Écris `plan 1` seul en première ligne : Lydite ne lit que la version 1, avant tout le reste.";
            return Err(refus(Code::PlanVersion, premiere, "la première ligne d'un plan est `plan 1`", correction));
        }
        let mut lecteur = Lecteur::new(mode);
        for ligne in lignes {
            lecteur.lire(ligne)?;
        }
        lecteur.finir()
    }

    /// Les preuves propres de ces tâches, un couple (tâche qui la porte, commande) chacune : pour chaque tâche, dans
    /// l'ordre, ses `tenues`, puis (son id, sa `preuve`) si elle en a une. Jamais la commande de la vague
    /// (`self.preuve`), et chaque commande une seule fois, sous la première tâche qui la porte : Lydite ne rejoue
    /// pas deux fois la même commande.
    pub(crate) fn propres(&self, taches: &[&Tache]) -> Vec<(String, String)> {
        let mut propres: Vec<(String, String)> = Vec::new();
        for tache in taches {
            let sienne = tache.preuve.iter().map(|commande| (tache.id.clone(), commande.clone()));
            for (qui, commande) in tache.tenues.iter().cloned().chain(sienne) {
                let de_la_vague = self.preuve.as_deref() == Some(commande.as_str());
                if !de_la_vague && !propres.iter().any(|(_, deja)| *deja == commande) {
                    propres.push((qui, commande));
                }
            }
        }
        propres
    }

    /// Les copies de `--n` : `n` tâches `1` à `n`, sans dépendance, qui jouent chacune `verifier` sur le même objectif.
    /// La vague n'a pas de preuve, donc pas d'assemblage. `n` va de 1 à [`NOMBRE_MAX`], ce que la ligne de commande
    /// garantit.
    pub(crate) fn copies(objectif: &str, verifier: Option<&str>, n: usize) -> Plan {
        let tache = |k: usize| Tache {
            id: k.to_string(),
            depend: Vec::new(),
            preuve: verifier.map(str::to_string),
            objectif: objectif.to_string(),
            ..Tache::default()
        };
        let taches = (1..=n).map(tache).collect();
        Plan { objectif: objectif.to_string(), preuve: None, rapport: None, forme: None, taches }
    }
}

/// Une ligne du plan : son numéro, à partir de 1, et son texte sans le `\r` final.
#[derive(Clone, Copy)]
struct Ligne<'a> {
    numero: usize,
    texte: &'a str,
}

/// Ce que la lecture a vu jusqu'ici, dans son mode. Tant qu'elle n'a vu aucune tâche, elle est dans l'en-tête.
struct Lecteur<'a, 'd> {
    mode: Mode<'d>,
    /// L'arbre de la base, au rejeu d'un découpage : de quoi dire la casse d'un chemin.
    base: Option<Base<'d>>,
    objectif: Option<&'a str>,
    preuve: Option<&'a str>,
    /// La ligne `report` de l'en-tête, avec le scan et le constat qu'elle nomme.
    rapport: Option<(&'a str, &'a str)>,
    /// La ligne `forme` de l'en-tête : la commande de mise en forme.
    forme: Option<&'a str>,
    taches: Vec<Brouillon<'a>>,
    /// Le rang dans `taches` de chaque id vu.
    ids: HashMap<&'a str, usize>,
}

/// Une tâche en cours de lecture : ses lignes, avant d'être d'un seul tenant.
struct Brouillon<'a> {
    /// Sa ligne `tache <id>`.
    ligne: Ligne<'a>,
    id: &'a str,
    /// Sa ligne `depend`, et les ids qu'elle nomme.
    depend: Option<(Ligne<'a>, Vec<&'a str>)>,
    preuve: Option<&'a str>,
    modele: Option<&'a str>,
    relance: Option<&'a str>,
    effort: Option<&'a str>,
    fichiers: Option<Vec<&'a str>>,
    /// Ses lignes `exact`, chacune avec son fichier et son texte.
    exacts: Vec<(Ligne<'a>, &'a str, &'a str)>,
    /// Ses lignes `sha256` et `place`, dans l'ordre du plan, chacune avec son fichier et son empreinte : un fichier
    /// posé est aussi une épingle.
    empreintes: Vec<(Ligne<'a>, &'a str, &'a str)>,
    /// Ses seules lignes `place`, dans l'ordre du plan : des mêmes lignes que dans `empreintes`.
    poses: Vec<(Ligne<'a>, &'a str, &'a str)>,
    /// Ses lignes `red`, chacune avec sa valeur : un fichier, ou `declared`.
    rouges: Vec<(Ligne<'a>, &'a str)>,
    critique: bool,
    /// Ses lignes indentées, chacune avec le nombre de retours à la ligne qui la séparent de la précédente : 0 pour la
    /// première, puis 1 de plus par ligne vide entre elles.
    objectif: Vec<(usize, &'a str)>,
    /// Les lignes vides vues depuis la dernière ligne indentée : elles ne comptent que si une autre ligne suit.
    vides: usize,
}

impl<'a> Brouillon<'a> {
    /// La ligne qui épingle déjà ce fichier dans la tâche, avec sa clé : `place` si elle le pose, `sha256` sinon.
    fn epingle(&self, fichier: &str) -> Option<(&'static str, Ligne<'a>)> {
        let &(ligne, ..) = self.empreintes.iter().find(|&&(_, vu, _)| vu == fichier)?;
        let pose = self.poses.iter().any(|&(posee, ..)| posee.numero == ligne.numero);
        Some((if pose { "place" } else { "sha256" }, ligne))
    }

    /// La correction d'une ligne d'épingle de la tâche : celle de `place` si la ligne pose le fichier, sinon celle de
    /// `sha256`.
    fn correction_de(&self, ligne: Ligne<'_>) -> &'static str {
        if self.poses.iter().any(|&(posee, ..)| posee.numero == ligne.numero) { PLACE } else { SHA256 }
    }

    fn donnee(&self, cle: &str) -> bool {
        match cle {
            "depend" => self.depend.is_some(),
            "preuve" => self.preuve.is_some(),
            "modele" => self.modele.is_some(),
            "relance" => self.relance.is_some(),
            "effort" => self.effort.is_some(),
            "fichiers" => self.fichiers.is_some(),
            "exact" | "sha256" | "red" | "place" => false,
            _ => self.critique,
        }
    }
}

impl<'a, 'd> Lecteur<'a, 'd> {
    fn new(mode: Mode<'d>) -> Lecteur<'a, 'd> {
        let base = match mode {
            Mode::Decoupe(Some(demande)) => Some(Base::new(demande.chemins)),
            Mode::Main | Mode::Commande | Mode::Decoupe(None) => None,
        };
        Lecteur {
            mode,
            base,
            objectif: None,
            preuve: None,
            rapport: None,
            forme: None,
            taches: Vec::new(),
            ids: HashMap::new(),
        }
    }

    /// Lit une ligne après la première.
    fn lire(&mut self, ligne: Ligne<'a>) -> Result<(), Refus> {
        let texte = ligne.texte;
        if texte.trim().is_empty() {
            // Une ligne vide ne dit rien, sauf entre deux lignes de l'objectif d'une tâche.
            if let Some(tache) = self.taches.last_mut().filter(|tache| !tache.objectif.is_empty()) {
                tache.vides += 1;
            }
            return Ok(());
        }
        if texte.starts_with([' ', '\t']) {
            return self.indentee(ligne);
        }
        match texte.strip_prefix("tache").filter(|id| id.is_empty() || id.starts_with([' ', '\t'])) {
            Some(id) => self.tache(ligne, id.trim()),
            None => self.cle(ligne),
        }
    }

    /// Une ligne indentée, non vide : elle continue l'objectif de la tâche en cours.
    fn indentee(&mut self, ligne: Ligne<'a>) -> Result<(), Refus> {
        let Some(tache) = self.taches.last_mut() else {
            let quoi = "cette ligne est indentée, et aucune ligne `tache <id>` ne la précède";
            return Err(refus(Code::PlanLigne, ligne, quoi, FORME));
        };
        let sauts = if tache.objectif.is_empty() { 0 } else { tache.vides + 1 };
        tache.vides = 0;
        tache.objectif.push((sauts, ligne.texte));
        Ok(())
    }

    /// Une ligne `tache <id>` : une tâche de plus, dans la limite de `NOMBRE_MAX` (12 pour un plan découpé), d'un id de
    /// la grammaire que le plan n'a pas encore donné.
    fn tache(&mut self, ligne: Ligne<'a>, id: &'a str) -> Result<(), Refus> {
        if matches!(self.mode, Mode::Decoupe(_)) && self.taches.len() == DECOUPEES_MAX {
            let quoi =
                format!("c'est la tâche {}, et un plan découpé en compte {DECOUPEES_MAX} au plus", DECOUPEES_MAX + 1);
            let correction = format!(
                "Regroupe les tâches en {DECOUPEES_MAX} au plus : chacune est une main, et un découpage plus fin n'en \
                 vaut pas davantage."
            );
            return Err(refus(Code::PlanBorne, ligne, quoi, correction));
        }
        if self.taches.len() == NOMBRE_MAX {
            let quoi = format!("c'est la tâche {}, et un plan en compte {NOMBRE_MAX} au plus", NOMBRE_MAX + 1);
            let correction = format!(
                "Répartis les tâches en plusieurs plans de {NOMBRE_MAX} au plus : chacune est une main du fil, qui \
                 n'en lit pas davantage par vague."
            );
            return Err(refus(Code::PlanLigne, ligne, quoi, correction));
        }
        let mot = |c: u8| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_');
        if id.is_empty() || !id.bytes().all(mot) {
            let quoi = if id.is_empty() {
                "il manque l'id".to_string()
            } else {
                format!("l'id {} n'est pas un mot de lettres et de chiffres ASCII, de `-` et de `_`", cite(id))
            };
            return Err(refus(Code::PlanIdentifiant, ligne, quoi, IDENTIFIANT));
        }
        if let Some(&rang) = self.ids.get(id) {
            let avant = self.taches[rang].ligne.numero;
            let quoi = format!("l'id {} est déjà celui de la tâche de la ligne {avant}", cite(id));
            return Err(refus(Code::PlanIdentifiant, ligne, quoi, IDENTIFIANT));
        }
        self.ids.insert(id, self.taches.len());
        self.taches.push(Brouillon {
            ligne,
            id,
            depend: None,
            preuve: None,
            modele: None,
            relance: None,
            effort: None,
            fichiers: None,
            exacts: Vec::new(),
            empreintes: Vec::new(),
            poses: Vec::new(),
            rouges: Vec::new(),
            critique: false,
            objectif: Vec::new(),
            vides: 0,
        });
        Ok(())
    }

    /// Une ligne `<clé> : <valeur>` : une clé de sa place, une fois, avant l'objectif de sa tâche, sans valeur blanche
    /// (sauf `depend`, qui peut n'en nommer aucune), et dont la valeur est de son domaine.
    fn cle(&mut self, ligne: Ligne<'a>) -> Result<(), Refus> {
        let faute = |quoi: String| refus(Code::PlanLigne, ligne, quoi, FORME);
        let Some((cle, valeur)) = ligne.texte.split_once(':') else {
            return Err(faute("elle n'est ni vide, ni indentée, ni `tache <id>`, ni `<clé> : <valeur>`".into()));
        };
        let (cle, valeur) = (cle.trim(), valeur.trim());
        let entete = self.taches.is_empty();
        let (permises, lieu, liste): (&[&str], _, _) = if entete {
            (&CLES_ENTETE, "de l'en-tête", "`objectif`, `preuve`, `report` ou `forme`")
        } else {
            (
                &CLES_TACHE,
                "d'une tâche",
                "`depend`, `preuve`, `modele`, `relance`, `effort`, `fichiers`, `critique`, `exact`, `sha256`, `red` \
                 ou `place`",
            )
        };
        if !permises.contains(&cle) {
            return Err(faute(format!("la clé {} n'est pas une clé {lieu} ({liste})", cite(cle))));
        }
        if self.taches.last().is_some_and(|tache| !tache.objectif.is_empty()) {
            let apres = "vient après les lignes indentées de la tâche, que ses clés précèdent";
            return Err(faute(format!("la clé {} {apres}", cite(cle))));
        }
        // La commande d'une tâche se rejoue hors du mur, avec les droits de l'humain : une main qui découpe n'en écrit
        // aucune, blanche ou non, et la vague joue la preuve que l'humain a donnée.
        if let Some(tache) = self.taches.last()
            && cle == "preuve"
            && matches!(self.mode, Mode::Decoupe(_))
        {
            let quoi =
                format!("la tâche {} porte une clé `preuve`, et aucune tâche d'un plan découpé n'en a", cite(tache.id));
            return Err(refus(Code::PlanBorne, ligne, quoi, SANS_PREUVE));
        }
        // Un plan écrit par une main ne fait jamais écrire Lydite : `place` est aux plans écrits à la main.
        if let Some(tache) = self.taches.last()
            && cle == "place"
            && matches!(self.mode, Mode::Decoupe(_))
        {
            let quoi = format!(
                "the task {} carries a `place` line, and a plan split by a hand never makes Lydite write a file",
                cite(tache.id)
            );
            return Err(refus(Code::PlanLigne, ligne, quoi, PLACE));
        }
        // Un plan né d'un rapport ne fait jamais écrire Lydite non plus : `report` précède toute tâche, donc toute
        // ligne `place`.
        if let Some(tache) = self.taches.last()
            && cle == "place"
            && self.rapport.is_some()
        {
            let quoi = format!(
                "the task {} carries a `place` line, and a plan born of a report never makes Lydite write a file",
                cite(tache.id)
            );
            return Err(refus(Code::PlanLigne, ligne, quoi, REPORT));
        }
        if cle == "report" && matches!(self.mode, Mode::Decoupe(_)) {
            let quoi = "a plan split by a hand carries no `report` line, which only a plan born of a report has";
            return Err(refus(Code::PlanLigne, ligne, quoi, REPORT));
        }
        // Lydite joue la commande de `forme` lui-même, dans le bac de chaque main : une main qui découpe n'en choisit
        // aucune, blanche ou non.
        if cle == "forme" && matches!(self.mode, Mode::Decoupe(_)) {
            let quoi = "a plan split by a hand carries no `forme` line, since Lydite itself runs its command";
            return Err(refus(Code::PlanLigne, ligne, quoi, SANS_FORME));
        }
        let donnee = match self.taches.last() {
            None if cle == "objectif" => self.objectif.is_some(),
            None if cle == "preuve" => self.preuve.is_some(),
            None if cle == "forme" => self.forme.is_some(),
            None => self.rapport.is_some(),
            Some(tache) => tache.donnee(cle),
        };
        if donnee {
            let ou = if entete { "dans l'en-tête" } else { "dans cette tâche" };
            return Err(faute(format!("la clé {} est déjà donnée {ou}", cite(cle))));
        }
        if valeur.is_empty() && cle != "depend" {
            let quoi = format!("la clé {} est blanche", cite(cle));
            return Err(refus(Code::PlanBlanc, ligne, quoi, blanche(entete, cle)));
        }
        let Some(tache) = self.taches.last_mut() else {
            if cle == "report" {
                let Some(rapport) = rapport_de_forme(valeur) else {
                    let quoi = format!("the value {} is not `<scan id> <finding id>`", cite(valeur));
                    return Err(refus(Code::PlanLigne, ligne, quoi, REPORT));
                };
                self.rapport = Some(rapport);
                return Ok(());
            }
            if cle == "forme" {
                self.forme = Some(valeur);
                return Ok(());
            }
            demandee(self.mode, ligne, cle, valeur)?;
            *(if cle == "objectif" { &mut self.objectif } else { &mut self.preuve }) = Some(valeur);
            return Ok(());
        };
        match cle {
            "depend" => tache.depend = Some((ligne, valeur.split_whitespace().collect())),
            "preuve" => tache.preuve = Some(valeur),
            "modele" | "relance" if !modele_permis(valeur, self.mode.commande()) => {
                let ecriture = ecriture_du_modele(self.mode.commande());
                let quoi = format!("le modèle {} ne s'écrit pas en {ecriture} sans `-` de tête", cite(valeur));
                let correction = if self.mode.commande() { MODELE_DE_COMMANDE } else { MODELE };
                return Err(refus(Code::PlanLigne, ligne, quoi, correction));
            }
            "modele" => tache.modele = Some(valeur),
            "relance" => tache.relance = Some(valeur),
            "effort" if !EFFORTS.contains(&valeur) => {
                let quoi = format!("l'effort {} n'est ni low, ni medium, ni high, ni xhigh, ni max", cite(valeur));
                return Err(refus(Code::PlanLigne, ligne, quoi, EFFORT));
            }
            "effort" => tache.effort = Some(valeur),
            "fichiers" => {
                let chemins: Vec<&str> = valeur.split_whitespace().collect();
                // Avant tout chemin : le passage en série compare ceux de deux tâches deux à deux.
                if matches!(self.mode, Mode::Decoupe(_)) && chemins.len() > FICHIERS_MAX {
                    let quoi = format!(
                        "elle nomme {} chemins, et la ligne `fichiers` d'une tâche d'un plan découpé en compte \
                         {FICHIERS_MAX} au plus",
                        chemins.len()
                    );
                    let correction = format!(
                        "Regroupe les chemins sous leurs dossiers : un dossier fini par `/` couvre ce qu'il \
                         contient, et une tâche en nomme {FICHIERS_MAX} au plus."
                    );
                    return Err(refus(Code::PlanBorne, ligne, quoi, correction));
                }
                for &chemin in &chemins {
                    // raccourci : un fichier dont le nom porte une virgule ne se nomme pas dans fichiers ; monter
                    // (l'accepter s'il est dans la base) quand un dépôt en a besoin
                    if chemin.contains(',') {
                        let quoi = format!("le chemin {} porte une virgule", cite(chemin));
                        let correction = "Sépare les chemins de `fichiers` par des blancs, sans virgule : Lydite lit \
                                          chaque mot comme un chemin, et `a.rs,` ou `a.rs,b.rs` serait un nom.";
                        return Err(refus(Code::PlanChemin, ligne, quoi, correction));
                    }
                    if let Some(faute) = hors_forme(chemin) {
                        let quoi = format!("le chemin {} {faute}", cite(chemin));
                        return Err(refus(Code::PlanChemin, ligne, quoi, CHEMIN));
                    }
                    sans_protege(self.mode, ligne, chemin)?;
                    if let Some(juste) = self.base.as_ref().and_then(|base| base.casse(chemin)) {
                        let quoi = format!("le chemin {} s'écrit {} dans la base", cite(chemin), cite(&juste));
                        let correction = format!(
                            "Écris-le {}, sous la casse que git lui connaît dans la base : Lydite compare les chemins \
                             exactement, et un écart de casse ferait rater le gel.",
                            cite(&juste)
                        );
                        return Err(refus(Code::PlanChemin, ligne, quoi, correction));
                    }
                }
                // Au rejeu d'un découpage, le découpeur peut encore se reprendre : un dossier de la base écrit sans sa
                // barre, que la ligne ne nomme pas aussi avec, est refusé ici.
                if let Some(base) = &self.base
                    && let Some(entree) = base.dossier_sans_barre(&chemins)
                {
                    let (quoi, correction) = sans_barre(tache.id, entree);
                    return Err(refus(Code::PlanChemin, ligne, quoi, correction));
                }
                tache.fichiers = Some(chemins);
            }
            "exact" => {
                let Some((fichier, texte)) = valeur.split_once(" : ").filter(|(_, texte)| !texte.is_empty()) else {
                    let quoi =
                        format!("la valeur {} n'est pas `<fichier> : <texte>` d'un texte non vide", cite(valeur));
                    return Err(refus(Code::PlanChemin, ligne, quoi, EXACT));
                };
                if let Some(faute) = hors_forme(fichier) {
                    let quoi = format!("le chemin {} {faute}", cite(fichier));
                    return Err(refus(Code::PlanChemin, ligne, quoi, CHEMIN));
                }
                sans_protege(self.mode, ligne, fichier)?;
                tache.exacts.push((ligne, fichier, texte));
            }
            "sha256" => {
                let Some((fichier, empreinte)) =
                    valeur.split_once(" : ").filter(|(_, empreinte)| !empreinte.is_empty())
                else {
                    let quoi = format!("the value {} is not `<file> : <hash>` with a hash", cite(valeur));
                    return Err(refus(Code::PlanChemin, ligne, quoi, SHA256));
                };
                let (blanc, dossier) =
                    (fichier.chars().any(|c| c.is_whitespace() || c.is_control()), fichier.ends_with('/'));
                if blanc || dossier || hors_forme(fichier).is_some() {
                    let quoi = format!(
                        "the file {} is not a file path as `fichiers` writes it, or has a blank or a control \
                         character, or is a folder",
                        cite(fichier)
                    );
                    return Err(refus(Code::PlanChemin, ligne, quoi, SHA256));
                }
                sans_protege(self.mode, ligne, fichier)?;
                let hexa = |c: u8| c.is_ascii_digit() || (b'a'..=b'f').contains(&c);
                if empreinte.len() != 64 || !empreinte.bytes().all(hexa) {
                    let quoi = format!("the hash {} is not 64 lowercase hexadecimal digits", cite(empreinte));
                    return Err(refus(Code::PlanLigne, ligne, quoi, SHA256));
                }
                if let Some((cle, avant)) = tache.epingle(fichier) {
                    let quoi = format!(
                        "the file {} is already pinned by the `{cle}` line {} of this task",
                        cite(fichier),
                        avant.numero
                    );
                    return Err(refus(Code::PlanLigne, ligne, quoi, SHA256));
                }
                tache.empreintes.push((ligne, fichier, empreinte));
            }
            "place" => {
                let Some((fichier, empreinte)) =
                    valeur.split_once(" : ").filter(|(_, empreinte)| !empreinte.is_empty())
                else {
                    let quoi = format!("the value {} is not `<file> : <hash>` with a hash", cite(valeur));
                    return Err(refus(Code::PlanChemin, ligne, quoi, PLACE));
                };
                let (blanc, dossier) =
                    (fichier.chars().any(|c| c.is_whitespace() || c.is_control()), fichier.ends_with('/'));
                if blanc || dossier || fichier.contains(',') || hors_forme(fichier).is_some() {
                    let quoi = format!(
                        "the file {} is not a file path as `fichiers` writes it, or has a blank, a comma or a \
                         control character, or is a folder",
                        cite(fichier)
                    );
                    return Err(refus(Code::PlanChemin, ligne, quoi, PLACE));
                }
                if let Some(lieu) = lieu_refuse(fichier) {
                    let quoi = format!("the file {} is {lieu}, and Lydite does not place it", cite(fichier));
                    return Err(refus(Code::PlanChemin, ligne, quoi, PLACE));
                }
                let hexa = |c: u8| c.is_ascii_digit() || (b'a'..=b'f').contains(&c);
                if empreinte.len() != 64 || !empreinte.bytes().all(hexa) {
                    let quoi = format!("the hash {} is not 64 lowercase hexadecimal digits", cite(empreinte));
                    return Err(refus(Code::PlanLigne, ligne, quoi, PLACE));
                }
                // Une seule fois par tâche, que le fichier soit déjà posé ou épinglé par un `sha256`.
                if let Some((cle, avant)) = tache.epingle(fichier) {
                    let quoi = format!(
                        "the file {} is already pinned by the `{cle}` line {} of this task",
                        cite(fichier),
                        avant.numero
                    );
                    return Err(refus(Code::PlanLigne, ligne, quoi, PLACE));
                }
                tache.empreintes.push((ligne, fichier, empreinte));
                tache.poses.push((ligne, fichier, empreinte));
            }
            "red" if valeur == DECLARE => {
                // `declared` est seule dans sa tâche : une autre ligne `red`, avant elle, la rend double.
                if let Some(&(avant, _)) = tache.rouges.first() {
                    let quoi = format!(
                        "`red : declared` is not alone in its task: the `red` line {} is already there",
                        avant.numero
                    );
                    return Err(refus(Code::PlanLigne, ligne, quoi, ROUGE));
                }
                tache.rouges.push((ligne, valeur));
            }
            "red" => {
                // Une ligne est un essai : son fichier, puis ceux qu'il lit, séparés par des blancs.
                let fichiers: Vec<&str> = valeur.split_whitespace().collect();
                // `declared` ne se dit qu'à lui seul : avec un fichier sur sa ligne, il est refusé.
                if fichiers.contains(&DECLARE) {
                    let quoi =
                        format!("`declared` stands alone on its `red` line, and this one names {}", cite(valeur));
                    return Err(refus(Code::PlanLigne, ligne, quoi, ROUGE));
                }
                for fichier in &fichiers {
                    let (controle, dossier) = (fichier.chars().any(char::is_control), fichier.ends_with('/'));
                    if controle || dossier || fichier.contains(',') || hors_forme(fichier).is_some() {
                        let quoi = format!(
                            "the file {} is not a file path as `fichiers` writes it, or has a comma or a control \
                             character, or is a folder",
                            cite(fichier)
                        );
                        return Err(refus(Code::PlanChemin, ligne, quoi, ROUGE));
                    }
                    sans_protege(self.mode, ligne, fichier)?;
                }
                for (rang, fichier) in fichiers.iter().enumerate() {
                    // Soit `declared` est déjà là (seule dans sa tâche), soit une ligne d'avant nomme ce fichier alors
                    // qu'il est un essai, sur elle ou sur celle-ci : seul un fichier lu se nomme sur plusieurs lignes.
                    let vue = tache.rouges.iter().find(|&&(_, vu)| {
                        let mut avant = vu.split_whitespace();
                        vu == DECLARE
                            || avant.next() == Some(*fichier)
                            || (rang == 0 && avant.any(|autre| autre == *fichier))
                    });
                    if let Some(&(avant, vu)) = vue {
                        let quoi = if vu == DECLARE {
                            format!(
                                "the task already says `red : declared` on line {}, which stands alone",
                                avant.numero
                            )
                        } else {
                            let nom = cite(fichier);
                            format!("the file {nom} is already named by the `red` line {} of this task", avant.numero)
                        };
                        return Err(refus(Code::PlanLigne, ligne, quoi, ROUGE));
                    }
                    // Ou plus haut sur cette ligne même.
                    if fichiers[..rang].contains(fichier) {
                        let quoi = format!("the file {} is named twice on this `red` line", cite(fichier));
                        return Err(refus(Code::PlanLigne, ligne, quoi, ROUGE));
                    }
                }
                tache.rouges.push((ligne, valeur));
            }
            _ if valeur != "oui" => {
                let quoi = format!("la clé « critique » vaut {}, et sa seule valeur est `oui`", cite(valeur));
                let correction =
                    "Écris `critique : oui` pour une tâche dont le travail va à la relecture, ou retire la ligne.";
                return Err(refus(Code::PlanLigne, ligne, quoi, correction));
            }
            _ => tache.critique = true,
        }
        Ok(())
    }

    /// La fin du plan : il a un objectif, une preuve et des tâches, chacune d'un objectif (et, découpé, de
    /// `fichiers` et de `modele`), dont les dépendances sont des tâches du plan, sans cycle. Puis les tâches qui
    /// partagent un chemin passent en série (`en_serie`).
    fn finir(self) -> Result<(Plan, Vec<Attente>), Refus> {
        let manque = |cle: &str| {
            let correction = format!("Écris `{cle} : <valeur>` après `plan 1`, avant la première tâche.");
            Refus::new(Code::PlanBlanc, format!("l'en-tête n'a pas de ligne `{cle} : …`"), correction)
        };
        let objectif = self.objectif.ok_or_else(|| manque("objectif"))?;
        let preuve = self.preuve.ok_or_else(|| manque("preuve"))?;
        let rapport = self.rapport.map(|(scan, constat)| (scan.to_string(), constat.to_string()));
        if self.taches.is_empty() {
            let correction = "Écris au moins une tâche : `tache <id>`, puis son objectif en lignes indentées.";
            return Err(Refus::new(Code::PlanBlanc, "le plan ne contient aucune tâche", correction));
        }
        let mut taches = Vec::with_capacity(self.taches.len());
        let mut dependances = Vec::with_capacity(self.taches.len());
        // Chaque fichier épinglé, avec la ligne, la tâche et l'empreinte de sa première mention.
        let mut epingles: HashMap<&str, (usize, &str, &str)> = HashMap::new();
        for brouillon in &self.taches {
            if brouillon.objectif.is_empty() {
                let quoi = format!(
                    "la tâche {} n'a pas d'objectif : aucune ligne indentée ne suit ses clés",
                    cite(brouillon.id)
                );
                let correction = "Écris l'objectif de la tâche en lignes indentées, sous ses clés.";
                return Err(refus(Code::PlanBlanc, brouillon.ligne, quoi, correction));
            }
            // Le rouge d'abord est exigé pour un rapport : aucune ligne `red` n'est fautive, la ligne `tache` l'est.
            if rapport.is_some() && brouillon.rouges.is_empty() {
                let quoi = format!(
                    "the task {} has no `red` line, and a plan born of a report is proved by a failing test first",
                    cite(brouillon.id)
                );
                return Err(refus(Code::PlanLigne, brouillon.ligne, quoi, REPORT));
            }
            // Chaque tâche d'un rapport est critique : sans relecture, la vague ne se relit pas, et sa relance de CI
            // perdrait son origine. Aucune ligne `critique` n'est fautive : la ligne `tache` l'est.
            if rapport.is_some() && !brouillon.critique {
                let quoi = format!(
                    "the task {} has no `critique : oui` line, and every task of a plan born of a report is reviewed",
                    cite(brouillon.id)
                );
                return Err(refus(Code::PlanLigne, brouillon.ligne, quoi, REPORT));
            }
            let absentes = match (self.mode, brouillon.fichiers.is_none(), brouillon.modele.is_none()) {
                (Mode::Main | Mode::Commande, ..) | (_, false, false) => None,
                (_, true, true) => Some("n'a ni `fichiers` ni `modele`"),
                (_, true, false) => Some("n'a pas de clé `fichiers`"),
                (_, false, true) => Some("n'a pas de clé `modele`"),
            };
            if let Some(absentes) = absentes {
                let quoi =
                    format!("la tâche {} {absentes}, que tout plan découpé donne à chaque tâche", cite(brouillon.id));
                return Err(refus(Code::PlanBorne, brouillon.ligne, quoi, DECOUPEE));
            }
            if let Some(fichiers) = &brouillon.fichiers {
                for &(ligne, fichier, _) in &brouillon.exacts {
                    if !fichiers.iter().any(|entree| couvre(entree, fichier)) {
                        let quoi = format!(
                            "le fichier {} n'est couvert par aucun chemin de `fichiers` de la tâche",
                            cite(fichier)
                        );
                        return Err(refus(Code::PlanChemin, ligne, quoi, EXACT));
                    }
                }
                for &(ligne, fichier, _) in &brouillon.empreintes {
                    if !fichiers.iter().any(|entree| couvre(entree, fichier)) {
                        let quoi =
                            format!("the file {} is not covered by any path of the task's `fichiers`", cite(fichier));
                        return Err(refus(Code::PlanChemin, ligne, quoi, brouillon.correction_de(ligne)));
                    }
                }
                for &(ligne, valeur) in &brouillon.rouges {
                    for fichier in valeur.split_whitespace().filter(|&fichier| fichier != DECLARE) {
                        if !fichiers.iter().any(|entree| couvre(entree, fichier)) {
                            let quoi = format!(
                                "the file {} is not covered by any path of the task's `fichiers`",
                                cite(fichier)
                            );
                            return Err(refus(Code::PlanChemin, ligne, quoi, ROUGE));
                        }
                    }
                }
            }
            // Un fichier n'a qu'une empreinte dans tout le plan : la seconde ligne qui le dit autrement est refusée.
            for &(ligne, fichier, empreinte) in &brouillon.empreintes {
                match epingles.get(fichier) {
                    Some(&(avant, tache, autre)) if autre != empreinte => {
                        let quoi = format!(
                            "the file {} is already pinned under another hash by the task {} (line {avant})",
                            cite(fichier),
                            cite(tache)
                        );
                        return Err(refus(Code::PlanLigne, ligne, quoi, brouillon.correction_de(ligne)));
                    }
                    Some(_) => {}
                    None => {
                        epingles.insert(fichier, (ligne.numero, brouillon.id, empreinte));
                    }
                }
            }
            let (mut depend, mut rangs) = (Vec::new(), Vec::new());
            if let Some((ligne, ids)) = &brouillon.depend {
                for &id in ids {
                    if id == brouillon.id {
                        let quoi = format!("la tâche {} dépend d'elle-même", cite(id));
                        let correction = "Retire cet id de la ligne `depend` : une tâche ne part qu'après ses \
                                          dépendances, donc jamais après elle-même.";
                        return Err(refus(Code::PlanDependance, *ligne, quoi, correction));
                    }
                    let Some(&rang) = self.ids.get(id) else {
                        let quoi = format!("la dépendance {} n'est l'id d'aucune tâche du plan", cite(id));
                        let correction = "Nomme dans `depend` des ids de tâches du plan, ceux de leur ligne \
                                          `tache <id>`, séparés par des blancs.";
                        return Err(refus(Code::PlanDependance, *ligne, quoi, correction));
                    };
                    depend.push(id.to_string());
                    rangs.push(rang);
                }
            }
            dependances.push(rangs);
            taches.push(Tache {
                id: brouillon.id.to_string(),
                depend,
                preuve: brouillon.preuve.map(str::to_string),
                objectif: objectif_de(&brouillon.objectif),
                modele: brouillon.modele.map(str::to_string),
                relance: brouillon.relance.map(str::to_string),
                effort: brouillon.effort.map(str::to_string),
                fichiers: brouillon.fichiers.as_ref().map(|chemins| chemins.iter().map(|c| c.to_string()).collect()),
                exacts: brouillon
                    .exacts
                    .iter()
                    .map(|&(_, fichier, texte)| (fichier.to_string(), texte.to_string()))
                    .collect(),
                empreintes: brouillon
                    .empreintes
                    .iter()
                    .map(|&(_, fichier, empreinte)| (fichier.to_string(), empreinte.to_string()))
                    .collect(),
                tenues: Vec::new(),
                poses: brouillon
                    .poses
                    .iter()
                    .map(|&(_, fichier, empreinte)| (fichier.to_string(), empreinte.to_string()))
                    .collect(),
                rouge: match brouillon.rouges.first() {
                    None => None,
                    Some(&(_, DECLARE)) => Some(Rouge::Declare),
                    Some(_) => Some(Rouge::Nommes(
                        brouillon
                            .rouges
                            .iter()
                            .map(|&(_, essai)| essai.split_whitespace().collect::<Vec<_>>().join(" "))
                            .collect(),
                    )),
                },
                critique: brouillon.critique,
            });
        }
        if let Some(cycle) = cycle(&dependances) {
            let mut ids: Vec<&str> = cycle.iter().map(|&rang| self.taches[rang].id).collect();
            ids.push(ids[0]);
            let premiere = &self.taches[cycle[0]];
            let ligne = premiere.depend.as_ref().map_or(premiere.ligne, |(ligne, _)| *ligne);
            let quoi = format!("cycle de dépendances : {} (chaque tâche dépend de la suivante)", ids.join(" → "));
            let correction = "Casse le cycle : retire de l'une de ces lignes `depend` la tâche qui reboucle, ou réunis \
                              les tâches qui s'attendent l'une l'autre.";
            return Err(refus(Code::PlanDependance, ligne, quoi, correction));
        }
        let attentes = en_serie(&mut taches, &dependances);
        let (objectif, preuve, forme) =
            (objectif.to_string(), Some(preuve.to_string()), self.forme.map(str::to_string));
        Ok((Plan { objectif, preuve, rapport, forme, taches }, attentes))
    }
}

/// La correction d'une clé blanche, selon sa place.
fn blanche(entete: bool, cle: &str) -> String {
    match (entete, cle) {
        (true, _) => format!("Écris une valeur après `{cle} :` : sans elle, Lydite n'a rien à lire."),
        (false, "preuve") => {
            "Écris la commande après `preuve :`, ou retire la ligne : la tâche joue alors la preuve de la vague.".into()
        }
        (false, "modele" | "relance") => {
            format!("Écris le modèle après `{cle} :`, ou retire la ligne : la tentative prend alors celui du profil.")
        }
        (false, "effort") => format!("Écris le niveau après `effort :`, ou retire la ligne : {EFFORT}"),
        (false, "fichiers") => "Écris après `fichiers :` les chemins que la tâche peut changer, ou retire la ligne : \
                                rien ne borne alors la tâche."
            .into(),
        (false, "exact") => {
            "Write `exact : <file> : <text>` after the key, or remove the line: the task then requires \
                             no text in that file."
                .into()
        }
        (false, "sha256") => "Write `sha256 : <file> : <hash>` after the key (the file as in `fichiers`, then its \
                              SHA-256, 64 lowercase hexadecimal digits), or remove the line: the task then pins \
                              no file."
            .into(),
        (false, "place") => {
            "Write `place : <file> : <sha256>` after the key (a file as in `fichiers`, then its SHA-256, \
                             64 lowercase hexadecimal digits), or remove the line: the task then places no file."
                .into()
        }
        (false, "red") => {
            "Write `red : <file>` after the key (a test file as in `fichiers`), or `red : declared` if the hand \
             names its test, or remove the line: the task then names no test."
                .into()
        }
        (false, _) => "Écris `critique : oui`, ou retire la ligne : la tâche n'est alors pas critique.".into(),
    }
}

/// Au rejeu d'un découpage, une clé de l'en-tête porte ce que Kraken a demandé, tel quel aux blancs du bord près :
/// l'objectif et la preuve de l'humain (6026). Dans un autre mode, rien n'est attendu.
fn demandee(mode: Mode<'_>, ligne: Ligne<'_>, cle: &str, valeur: &str) -> Result<(), Refus> {
    let Mode::Decoupe(Some(demande)) = mode else { return Ok(()) };
    let attendue = if cle == "objectif" { demande.objectif } else { demande.preuve };
    if valeur == attendue.trim() {
        return Ok(());
    }
    let quoi = format!("la clé {} vaut {}, et Lydite a demandé {}", cite(cle), cite(valeur), cite(attendue));
    let correction = format!(
        "Écris l'en-tête que Lydite a demandé, tel quel : `objectif : {}`, puis `preuve : {}`.",
        demande.objectif.trim(),
        demande.preuve.trim()
    );
    Err(refus(Code::PlanEntete, ligne, quoi, correction))
}

/// Le scan et le constat d'une valeur de `report` : `scan_` et 24 hexadécimaux minuscules, une espace, puis `hsf_` ou
/// `cand_` et 24 hexadécimaux minuscules ; `None` pour tout autre texte.
fn rapport_de_forme(valeur: &str) -> Option<(&str, &str)> {
    let (scan, constat) = valeur.split_once(' ')?;
    let constat_juste = constats::identite_de_forme(constat, "hsf_") || constats::identite_de_forme(constat, "cand_");
    (constats::scan_bien_forme(scan) && constat_juste).then_some((scan, constat))
}

/// Un modèle de `modele` ou de `relance`, comme au profil : sans `-` de tête, que la ligne de commande d'une main
/// prendrait pour une option, et dans l'écriture de `profil::nom_de_modele`, que `large` choisit (la sorte
/// `commande`).
fn modele_permis(modele: &str, large: bool) -> bool {
    !modele.starts_with('-') && nom_de_modele(modele, large)
}

/// Ce qui écarte un chemin de `fichiers` de la forme que git écrit, s'il y a quelque chose : `None` pour un chemin
/// relatif à la racine du dépôt, en noms séparés par `/` (un `/` final pour un dossier), hors de `.git/` et de
/// `.claude/`.
pub(crate) fn hors_forme(chemin: &str) -> Option<&'static str> {
    if chemin.contains('\\') {
        return Some("s'écrit avec une barre inverse, et git sépare les noms par `/`");
    }
    let lecteur = matches!(chemin.as_bytes(), [lettre, b':', ..] if lettre.is_ascii_alphabetic());
    if chemin.starts_with('/') || lecteur {
        return Some("est absolu");
    }
    for nom in chemin.strip_suffix('/').unwrap_or(chemin).split('/') {
        // Windows ôte les points et les blancs de fin d'un nom : `.git.` y est `.git`.
        let lu = nom.trim_end_matches(['.', ' ']);
        if nom == ".." {
            return Some("sort du dépôt par `..`");
        }
        if lu.is_empty() {
            return Some("a un nom vide ou fait de points");
        }
        if lu.eq_ignore_ascii_case(".git") {
            return Some("est sous `.git/`");
        }
        if lu.eq_ignore_ascii_case(".claude") {
            return Some("est sous `.claude/`");
        }
    }
    None
}

/// Le refus 6024 d'une ligne `fichiers`, `exact`, `sha256` ou `red` qui nomme un fichier protégé d'office
/// ([`protege_d_office`]) : aucune main ne le change (7018), et la tâche qui le demande se paierait pour rien. Un
/// dossier n'est en cause que si tout ce qu'il contient est protégé : `.codex/` l'est, `docs/` et `.agents/` non, même
/// s'ils contiennent un tel fichier, que le 7018 garde. Écrit sans sa barre, `.agents` est un fichier à la place d'un
/// dossier qui mène à un nom protégé : il est refusé, et le conseil donne l'écriture du dossier, qui se lit.
///
/// Un plan découpé se lit quand même : le découpeur est payé, et un refus d'ici lui coûterait une relance, ou lui
/// ferait taire ce que l'objectif demande. `decouper_cmd` relit son plan en [`Mode::Main`], et le rend entier à
/// l'humain.
fn sans_protege(mode: Mode<'_>, ligne: Ligne<'_>, chemin: &str) -> Result<(), Refus> {
    if matches!(mode, Mode::Decoupe(_)) {
        return Ok(());
    }
    // Ce que le chemin contiendrait est protégé : il est un de ces noms, ou dessous.
    if protege_d_office(&format!("{}/x", chemin.trim_end_matches('/'))) {
        let quoi = format!("the path {} is always protected from a hand", cite(chemin));
        return Err(refus(Code::PlanChemin, ligne, quoi, PROTEGE));
    }
    // Sinon il n'en est que le début.
    if !chemin.ends_with('/') && protege_d_office(chemin) {
        let quoi = format!("the path {} without a final `/` names a file always protected from a hand", cite(chemin));
        return Err(refus(Code::PlanChemin, ligne, quoi, dossier_a_sa_barre(chemin)));
    }
    Ok(())
}

/// Ce qui fait que Lydite ne pose pas ce fichier, s'il y a quelque chose : ce que la forge et le gel refusent déjà à
/// une main. Un chemin sous `.github/` à la racine (en toute casse, avec les points et les blancs de fin que Windows
/// ôte), ou protégé d'office ([`protege_d_office`]) ; `hors_forme` écarte déjà `.git` et `.claude`, à tout niveau.
fn lieu_refuse(chemin: &str) -> Option<&'static str> {
    if sous_github(chemin) {
        return Some("under `.github/`");
    }
    protege_d_office(chemin).then_some("always protected from a hand")
}

/// L'arbre de la base : chaque chemin, fichier ou dossier (fini par `/`), tel que git l'écrit, puis le même par sa
/// forme en minuscules, de quoi dire la casse d'un chemin écrit autrement.
struct Base<'d> {
    exacts: HashSet<&'d str>,
    minuscules: HashMap<String, &'d str>,
}

impl<'d> Base<'d> {
    /// L'arbre de ces chemins de fichiers, et de leurs dossiers.
    fn new(chemins: &'d [String]) -> Base<'d> {
        let mut base = Base { exacts: HashSet::new(), minuscules: HashMap::new() };
        for chemin in chemins {
            let dossiers = chemin.match_indices('/').map(|(fin, _)| &chemin[..=fin]);
            for vu in iter::once(chemin.as_str()).chain(dossiers) {
                if base.exacts.insert(vu) {
                    base.minuscules.entry(vu.to_lowercase()).or_insert(vu);
                }
            }
        }
        base
    }

    /// Le chemin sous la casse de la base, s'il y paraît sous une autre : chacun de ses dossiers, puis lui, tels que la
    /// base les écrit ; un nom qu'elle ne connaît pas, et ce qui le suit, restent tels quels. `None` si le chemin est
    /// déjà sous sa casse, ou neuf.
    fn casse(&self, chemin: &str) -> Option<String> {
        let mut juste = String::with_capacity(chemin.len());
        let mut reste = chemin;
        while !reste.is_empty() {
            let (nom, suite) = reste.split_at(reste.find('/').map_or(reste.len(), |fin| fin + 1));
            let vu = format!("{juste}{nom}");
            if self.exacts.contains(vu.as_str()) {
                juste = vu;
            } else if let Some(&ecrit) = self.minuscules.get(&vu.to_lowercase()) {
                juste = ecrit.to_string();
            } else {
                juste = vu + suite;
                break;
            }
            reste = suite;
        }
        (juste != chemin).then_some(juste)
    }

    /// La première entrée de `fichiers` qui nomme un dossier de la base sans son `/` final, quand `entrees` ne le nomme
    /// pas aussi avec : un fichier peut prendre la place d'un dossier, et une tâche qui nomme `src` et `src/` le dit.
    /// Un nom que la base n'a pas est neuf, et reste permis.
    fn dossier_sans_barre<'e, S: AsRef<str>>(&self, entrees: &'e [S]) -> Option<&'e str> {
        let est_aussi_avec =
            |entree: &str| entrees.iter().any(|autre| autre.as_ref().strip_suffix('/') == Some(entree));
        entrees
            .iter()
            .map(AsRef::as_ref)
            .find(|entree| self.exacts.contains(format!("{entree}/").as_str()) && !est_aussi_avec(entree))
    }
}

/// Le refus 6024 d'une entrée de `fichiers` qui nomme un dossier de la base sans son `/` final : ce qu'il voit (la
/// tâche et l'entrée) et sa correction, qui donne l'écriture juste.
fn sans_barre(id: &str, entree: &str) -> (String, String) {
    let quoi = format!("the task {} names the folder {} of the base without its final `/`", cite(id), cite(entree));
    let correction = format!(
        "Write {} in the `fichiers` of the task: a folder of the base ends with `/` and covers what it holds, while \
         the name without it covers no file under the folder, and every change there would be refused.",
        cite(&format!("{entree}/"))
    );
    (quoi, correction)
}

/// Le refus 6024 de la première entrée de `fichiers` d'une tâche de `plan` qui nomme un dossier de la base sans son `/`
/// final (et que les `fichiers` de la même tâche ne nomment pas aussi avec). `chemins` est l'arbre de la base, tel que
/// [`Demande::chemins`] le dit : depuis la racine du dépôt. Un nom que la base n'a pas est neuf, et reste permis. Pour
/// `--plan` et `lydite rehearse` ; un plan découpé est jugé à son rejeu, ligne à ligne.
pub(crate) fn dossiers_sans_barre(plan: &Plan, chemins: &[String]) -> Result<(), Refus> {
    let base = Base::new(chemins);
    for tache in &plan.taches {
        let Some(fichiers) = &tache.fichiers else { continue };
        if let Some(entree) = base.dossier_sans_barre(fichiers) {
            let (quoi, correction) = sans_barre(&tache.id, entree);
            return Err(Refus::new(Code::PlanChemin, quoi, correction));
        }
    }
    Ok(())
}

/// Un chemin est sous `.github/` à la racine : son premier nom est `.github`, en toute casse et sans les points et les
/// blancs de fin que Windows ôte. Ce que la forge refuse à une main, et qu'un plan donné avec `--pr` ne peut nommer.
pub(crate) fn sous_github(chemin: &str) -> bool {
    let premier = chemin.split('/').next().unwrap_or_default().trim_end_matches(['.', ' ']);
    premier.eq_ignore_ascii_case(".github")
}

/// La ligne qui précède, dans l'objectif d'une tâche bâtie par Lydite, les preuves qu'il rejouera après son travail.
pub(crate) const REJOUERA: &str = "Lydite rejouera aussi ces preuves après ton travail, garde-les vertes :";

/// `objectif`, suivi, si `tenues` n'est pas vide, de la ligne [`REJOUERA`] puis d'une commande par ligne : une rouge à
/// la fusion perdrait toute la vague, la main doit donc savoir ce que Lydite rejouera. Sans `tenues`, `objectif` tel
/// quel.
pub(crate) fn objectif_avec_les_preuves(objectif: String, tenues: &[(String, String)]) -> String {
    if tenues.is_empty() {
        return objectif;
    }
    let commandes: Vec<&str> = tenues.iter().map(|(_, commande)| commande.as_str()).collect();
    format!("{objectif}\n{REJOUERA}\n{}", commandes.join("\n"))
}

/// Le chemin `entree` de `fichiers` couvre `chemin` : il l'est, ou c'est un dossier (fini par `/`) qui le contient. La
/// comparaison est exacte, octet à octet, comme git rend les chemins : sensible à la casse sous Windows comme ailleurs.
pub(crate) fn couvre(entree: &str, chemin: &str) -> bool {
    entree == chemin || (entree.ends_with('/') && chemin.starts_with(entree))
}

/// Le chemin que deux tâches partagent, s'il y en a un : de deux de leurs chemins dont l'un couvre l'autre, le plus
/// étroit. Une tâche sans `fichiers` n'en partage aucun.
fn partage<'t>(une: &'t Tache, autre: &'t Tache) -> Option<&'t str> {
    let (siens, autres) = (une.fichiers.as_deref()?, autre.fichiers.as_deref()?);
    siens.iter().find_map(|sien| {
        autres.iter().find_map(|autre| match (couvre(sien, autre), couvre(autre, sien)) {
            (true, _) => Some(autre.as_str()),
            (_, true) => Some(sien.as_str()),
            _ => None,
        })
    })
}

/// Un ordre topologique du plan : les dépendances d'abord, puis l'ordre du fichier. Parmi les tâches dont toutes les
/// dépendances sont placées, la première du fichier vient d'abord. Le plan est sans cycle (`cycle`) : toutes y sont.
pub(crate) fn topologique(dependances: &[Vec<usize>]) -> Vec<usize> {
    let mut restantes: Vec<usize> = dependances.iter().map(Vec::len).collect();
    let mut suivantes = vec![Vec::new(); dependances.len()];
    for (tache, siennes) in dependances.iter().enumerate() {
        for &dependance in siennes {
            suivantes[dependance].push(tache);
        }
    }
    let mut pretes: BinaryHeap<Reverse<usize>> =
        (0..dependances.len()).filter(|&tache| restantes[tache] == 0).map(Reverse).collect();
    let mut ordre = Vec::with_capacity(dependances.len());
    while let Some(Reverse(tache)) = pretes.pop() {
        ordre.push(tache);
        for &suivante in &suivantes[tache] {
            restantes[suivante] -= 1;
            if restantes[suivante] == 0 {
                pretes.push(Reverse(suivante));
            }
        }
    }
    ordre
}

/// Fait passer en série les tâches qui partagent un chemin, et rend les dépendances ajoutées, chacune aussi au
/// `depend` de sa tâche. Les tâches se prennent dans un ordre topologique du plan (`topologique`) : chacune regarde
/// celles d'avant, de la plus proche à la plus lointaine, et attend celle qui partage un de ses chemins et dont elle
/// ne dépend pas déjà, même de loin. Une suite de tâches qui partagent un chemin s'enchaîne donc d'une dépendance
/// à la suivante. Toute dépendance ajoutée va vers une tâche d'avant dans cet ordre, qui reste topologique : aucune
/// ne fait de cycle.
// raccourci : les tâches se comparent deux à deux, chemin à chemin, et le coût croît avec le carré du nombre de
// chemins ; un plan écrit à la main de milliers de tâches ou de chemins se lit lentement (un plan découpé a 12 tâches
// de `FICHIERS_MAX` chemins au plus, ce que `cle` impose) ; monter vers un index des chemins s'il s'en écrit
fn en_serie(taches: &mut [Tache], dependances: &[Vec<usize>]) -> Vec<Attente> {
    let mut attentes = Vec::new();
    if taches.iter().all(|tache| tache.fichiers.is_none()) {
        return attentes;
    }
    let ordre = topologique(dependances);
    // Les ancêtres de chaque tâche, celles dont elle dépend même de loin : un bit par rang du plan.
    let mots = taches.len().div_ceil(64);
    let mut ancetres: Vec<Vec<u64>> = vec![Vec::new(); taches.len()];
    for (place, &tache) in ordre.iter().enumerate() {
        let mut siens = vec![0; mots];
        for &dependance in &dependances[tache] {
            ajouter(&mut siens, &ancetres[dependance], dependance);
        }
        for &avant in ordre[..place].iter().rev() {
            if siens[avant / 64] & (1 << (avant % 64)) != 0 {
                continue;
            }
            let Some(chemin) = partage(&taches[tache], &taches[avant]).map(str::to_string) else { continue };
            let attend = taches[avant].id.clone();
            taches[tache].depend.push(attend.clone());
            attentes.push(Attente { tache: taches[tache].id.clone(), attend, chemin });
            ajouter(&mut siens, &ancetres[avant], avant);
        }
        ancetres[tache] = siens;
    }
    attentes
}

/// Ajoute aux ancêtres `siens` la tâche de rang `rang`, et ses ancêtres à elle, `les_siens`.
fn ajouter(siens: &mut [u64], les_siens: &[u64], rang: usize) {
    for (mot, autre) in siens.iter_mut().zip(les_siens) {
        *mot |= autre;
    }
    siens[rang / 64] |= 1 << (rang % 64);
}

/// Le texte du plan : ses octets en UTF-8, le BOM de tête ôté. Une marque UTF-16 ou un octet hors de l'UTF-8 est le
/// refus 6017, qui dit le rang de l'octet (à partir de 1, BOM compris) et sa ligne.
fn en_utf8(octets: &[u8]) -> Result<&str, Refus> {
    let marque = match octets {
        [0xFF, 0xFE, ..] => Some("FF FE"),
        [0xFE, 0xFF, ..] => Some("FE FF"),
        _ => None,
    };
    if let Some(marque) = marque {
        let preuve = format!("le plan commence par les octets {marque}, la marque d'un texte en UTF-16");
        return Err(Refus::new(Code::PlanEncodage, preuve, REECRIRE));
    }
    let (bom, utf8) = match octets.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        Some(reste) => (3, reste),
        None => (0, octets),
    };
    str::from_utf8(utf8).map_err(|erreur| {
        let avant = erreur.valid_up_to();
        let ligne = utf8[..avant].iter().filter(|&&octet| octet == b'\n').count() + 1;
        let octet = utf8.get(avant).map_or_else(String::new, |octet| format!(" ({octet:#04X})"));
        let preuve = format!("l'octet de rang {}{octet}, ligne {ligne}, n'est pas de l'UTF-8", bom + avant + 1);
        Refus::new(Code::PlanEncodage, preuve, REECRIRE)
    })
}

/// Le refus d'une ligne du plan : son numéro et son texte d'abord, puis ce qui ne va pas.
fn refus(code: Code, ligne: Ligne<'_>, quoi: impl Display, correction: impl Into<String>) -> Refus {
    Refus::new(code, format!("ligne {} {} : {quoi}", ligne.numero, cite(ligne.texte)), correction)
}

/// Un bout du fichier pour une preuve : entre guillemets français, ses caractères de contrôle écrits (`\t`, `\x1b`), et
/// coupé à `CITE_MAX` caractères. Une ligne peut être immense, ou piéger un terminal.
fn cite(texte: &str) -> String {
    let mut citation = String::from("« ");
    for c in texte.chars().take(CITE_MAX) {
        if c.is_control() {
            citation.extend(c.escape_default());
        } else {
            citation.push(c);
        }
    }
    if texte.chars().nth(CITE_MAX).is_some() {
        citation.push('…');
    }
    citation.push_str(" »");
    citation
}

/// L'objectif d'une tâche : ses lignes sans leur indentation commune (la plus longue suite de blancs par quoi elles
/// commencent toutes), chacune après les retours à la ligne qui la séparent de la précédente.
fn objectif_de(lignes: &[(usize, &str)]) -> String {
    let commune = lignes
        .iter()
        .map(|(_, ligne)| &ligne[..ligne.len() - ligne.trim_start_matches([' ', '\t']).len()])
        .reduce(|commune, indentation| {
            let egaux = commune.bytes().zip(indentation.bytes()).take_while(|(a, b)| a == b).count();
            &commune[..egaux]
        })
        .unwrap_or_default();
    let mut objectif = String::new();
    for &(sauts, ligne) in lignes {
        objectif.extend(iter::repeat_n('\n', sauts));
        objectif.push_str(ligne.strip_prefix(commune).unwrap_or(ligne));
    }
    objectif
}

/// Un cycle des dépendances, s'il y en a un : le rang de ses tâches, chacune dépendant de la suivante, la dernière de
/// la première. Le parcours en profondeur se fait sans récursion : 10 000 tâches en chaîne n'empilent pas 10 000
/// appels.
fn cycle(dependances: &[Vec<usize>]) -> Option<Vec<usize>> {
    #[derive(Clone, Copy, PartialEq)]
    enum Vu {
        Non,
        SurLeChemin,
        Fini,
    }
    let mut vus = vec![Vu::Non; dependances.len()];
    for depart in 0..dependances.len() {
        if vus[depart] != Vu::Non {
            continue;
        }
        vus[depart] = Vu::SurLeChemin;
        // Les tâches en cours, chacune avec le rang de la prochaine dépendance à suivre.
        let mut chemin = vec![(depart, 0)];
        while let Some((tache, suite)) = chemin.last_mut() {
            let Some(&voisine) = dependances[*tache].get(*suite) else {
                vus[*tache] = Vu::Fini;
                chemin.pop();
                continue;
            };
            *suite += 1;
            match vus[voisine] {
                Vu::Non => {
                    vus[voisine] = Vu::SurLeChemin;
                    chemin.push((voisine, 0));
                }
                Vu::SurLeChemin => {
                    let debut = chemin.iter().position(|&(tache, _)| tache == voisine)?;
                    return Some(chemin[debut..].iter().map(|&(tache, _)| tache).collect());
                }
                Vu::Fini => {}
            }
        }
    }
    None
}

#[cfg(test)]
mod tests;
