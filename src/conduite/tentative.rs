use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::branchements::claude::{ErreurMain, jouer, temporaire};
use crate::branchements::muree;
use crate::branchements::srt::rejouer_et_finir;
use crate::coeur::cles::{CleVue, queue_sans_couper};
use crate::coeur::fil::Heures;
use crate::coeur::plan::Rouge;
use crate::coeur::profil::{Demande, Profil};
use crate::coeur::protocole::{Attendu, Constat};
use crate::conduite::heures::rejouer_a_l_heure;
use crate::conduite::socle::{GESTE, OUTILS, socle};

const PREUVE: &str = "\n\nQuand tu as fini, joue toi-même le test qui prouve ton travail. La dernière ligne \
de ta réponse est exactement PREUVE: vert si le test passe, sinon PREUVE: rouge.";

/// Le plafond, en caractères, de la couche fixe d'une main de tâche, mesurée sur [`consigne`] aux pièces vides, pour
/// chaque variante de la preuve et du rouge d'abord (sans `red`, fichiers nommés, `declared`) : la plus grande,
/// arrondie au 500 supérieur.
#[cfg(test)]
pub(crate) const PLAFOND: usize = 2000;

/// Les lignes fixes que la consigne d'une main de tâche porte après l'objectif : la sortie honnête, quand aucun code
/// honnête ne passe le test, et le périmètre des fichiers.
const HONNETETE: &str = "If the request and a test contradict each other, so that no honest code can pass the \
test, do not bend the code to the test (no forced case, no branch for a test, no constant tuned to its seeds, no \
weakened test): write `IMPOSSIBLE: <reason>` as the last line of your answer and stop. A reasoned refusal is a valid \
result. Write that line only when the task cannot be done, or when the request itself asks for it, never to say that \
this case does not apply.";

const PERIMETRE: &str = "Change only the files of your task; the other tasks do the rest.";

/// La phrase fixe qui suit la ligne des fichiers : le gel est de Lydite, et le réglage de la main refuse `git commit`.
const COMMIT: &str = "Lydite commits your work itself: do not run git commit.";

/// Le début du texte de l'issue d'une tâche classée impossible : Kraken l'écrit lui-même en tête, et la raison de la
/// main suit. Il ne sert qu'à dire l'issue ; aucune décision ne le lit.
pub(crate) const IMPOSSIBLE: &str = "impossible (declared): ";

/// L'échec d'une tentative, du point où elle le rend jusqu'à celui où la vague décide.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Echec {
    /// La main a déclaré sa tâche impossible (`IMPOSSIBLE: <raison>`) ; la raison est la sienne. Classée sans relance.
    /// Elle est crue sur parole, ou sa preuve rejouée est rouge : voir [`tenter`].
    Impossible(String),
    /// La main a fini sur `IMPOSSIBLE: <raison>`, mais Lydite a rejoué la mise en forme puis la preuve sur son travail,
    /// et la preuve est verte. La raison est la sienne. Sa tentative se note rouge et déclarée, et elle repart une
    /// fois, son travail jamais pris, avec [`contradiction`] en contexte.
    Contredite(String),
    /// Une coupure de l'API (`protocole::coupure`) : son statut HTTP, puis l'erreur de la main en texte. Elle repart
    /// une fois, sans compter comme une relance.
    Coupure(u16, String),
    /// Kraken a tué la main à son délai (`ErreurMain::Tuee`) ; le texte de son erreur. Refusée sans relance à la
    /// première tentative.
    Tuee(String),
    /// La main a atteint son plafond de dépense (`protocole::plafond_atteint`) ; le texte de son erreur. Refusée sans
    /// relance, à toute tentative : la suite revient à l'humain.
    Plafond(String),
    /// La clé du fournisseur est dans ce qu'une main de la sorte `commande` a laissé (`Vague::sans_la_cle`) ; `trouvee`
    /// dit où, sans la clé, et `preuve`, si une preuve rejouée a pu la dire. Refusée sans relance, à toute tentative.
    Cle { trouvee: String, preuve: bool },
    /// Un arrêt a été demandé, ou la clé refusée à une autre main, pendant la pause d'une tentative qui repartait : sa
    /// main n'est pas partie. Le texte le dit.
    Retenue(String),
    /// L'API a refusé la clé ou la connexion de la main (`protocole::cle_refusee`) ; le texte de son erreur. Refusée
    /// sans relance, et aucune autre main de la vague ne part.
    CleRefusee(String),
    /// Toute autre erreur, dite en texte. Suit la relance.
    Erreur(String),
}

impl Echec {
    /// Le texte de l'échec, quel qu'il soit : la raison de la main, ou une erreur.
    pub(crate) fn texte(&self) -> &str {
        match self {
            Self::Impossible(texte) | Self::Contredite(texte) | Self::Coupure(_, texte) | Self::Tuee(texte) => texte,
            Self::Plafond(texte) | Self::Cle { trouvee: texte, .. } | Self::CleRefusee(texte) => texte,
            Self::Retenue(texte) | Self::Erreur(texte) => texte,
        }
    }
}

/// La raison de la dernière ligne non vide du texte d'une main si elle commence par `IMPOSSIBLE`, suivi de blancs
/// éventuels puis de `:`. Une ligne `IMPOSSIBLE` ailleurs ne compte pas.
fn declare_impossible(texte: &str) -> Option<&str> {
    let derniere = texte.lines().rev().find(|ligne| !ligne.trim().is_empty())?;
    let reste = derniere.trim().strip_prefix("IMPOSSIBLE")?;
    Some(reste.trim_start().strip_prefix(':')?.trim())
}

/// Le texte que reçoit en contexte la main dont la ligne `IMPOSSIBLE: <raison>` est contredite par sa preuve verte
/// ([`Echec::Contredite`]) : elle finit sans cette ligne si son travail est fait, ou la réécrit, et la tâche est alors
/// mise de côté.
pub(crate) fn contradiction(raison: &str) -> String {
    format!(
        "the answer ends with `IMPOSSIBLE: {raison}`, but Lydite replayed the proof on this work, and it passes. If \
         the work is done, finish without that line. If you mean it, write it again: Lydite then sets the task aside."
    )
}

/// Vrai si la raison d'une main déclarée impossible commence par `not proved:`, sans égard à la casse : un plan né d'un
/// rapport demande ces mots quand aucun essai ne montre le défaut, et la preuve verte y est attendue.
fn raison_non_prouvee(raison: &str) -> bool {
    const MOTS: &str = "not proved:";
    raison.get(..MOTS.len()).is_some_and(|debut| debut.eq_ignore_ascii_case(MOTS))
}

/// Les essais que la main nomme dans sa réponse, dans l'ordre, chacun une fois : une ligne par essai, dont le début,
/// blancs ôtés, est `RED:` ; le reste de la ligne, blancs ôtés, est le fichier du test et ceux qu'il lit, que
/// l'appelant coupe aux blancs (`essais_du_test`). Une ligne `RED:` sans rien nomme le texte vide, que l'appelant
/// refuse comme tout chemin hors de la forme de `fichiers`. Une ligne qui n'est pas ainsi, ou qui a `RED:` ailleurs
/// que dans son début, ne compte pas.
pub(crate) fn declare_rouge(texte: &str) -> Vec<&str> {
    let mut fichiers: Vec<&str> = Vec::new();
    for fichier in texte.lines().filter_map(|ligne| ligne.trim().strip_prefix("RED:")).map(str::trim) {
        if !fichiers.contains(&fichier) {
            fichiers.push(fichier);
        }
    }
    fichiers
}

/// Les lignes que la consigne d'une tâche à `red` ajoute après les épingles : ce que Lydite rejoue, sur la base plus
/// les seuls fichiers du test, et où écrire le test pour qu'il puisse rougir.
fn lignes_du_rouge(rouge: &Rouge) -> Vec<String> {
    let ou_ecrire = "Write the test in its own file, apart from the fix, in a file that the base already compiles or \
                     collects (in Rust: a module that the base declares, or a file under `tests/`): a test in the \
                     file of the fix, or in a file that the base does not run, cannot fail on the base. Make the test \
                     itself fail: a proof that ends there with code 126 or 127, a program that is missing, does not \
                     count.";
    let mut lignes = Vec::new();
    match rouge {
        Rouge::Nommes(essais) => {
            lignes.push(
                "Red first: Lydite replays the proof on the base plus only these files, and it must fail there; \
                 then it must pass with your whole change:"
                    .to_string(),
            );
            lignes.extend(essais.iter().cloned());
            if essais.len() > 1 {
                lignes.push("It must also fail there with the files of each of these lines alone.".to_string());
            }
        }
        Rouge::Declare => {
            lignes.push(
                "Red first: Lydite replays the proof on the base plus only the test files you name, and it must \
                 fail there; then it must pass with your whole change."
                    .to_string(),
            );
            lignes.push(
                "Name each test file at the end of your answer, one line `RED: <file>` each, with the changed files \
                 that it reads on the same line, separated by blanks: the proof must fail there with each line \
                 alone. A file that several tests read goes on each of their lines. Ten lines at most."
                    .to_string(),
            );
        }
    }
    lignes.push(ou_ecrire.to_string());
    lignes
}

/// Un résultat pris ; `prouve` est faux quand aucune commande de vérification ne l'a rejoué.
#[derive(Debug)]
pub(crate) struct Pris {
    pub(crate) sortie: String,
    pub(crate) prouve: bool,
}

/// Le juge d'une main dont la preuve prêtée est une commande de Kraken : le découpeur (`decoupage.rs`), puis le
/// relecteur. Kraken ne relance pas cette commande par une coquille : il lit lui-même ce que la main a laissé dans son
/// bac, et rend `Ok`, ou l'erreur qui rougit la tentative et que la relance reçoit. La ligne `PREUVE:` de la main ne
/// compte pas.
pub(crate) type Juge<'a> = &'a (dyn Fn(&Path) -> Result<(), String> + Sync);

/// Ce que la main reçoit : l'objectif, l'erreur de la tentative précédente s'il y en a une, puis la preuve qu'on attend
/// d'elle. Les `poses` (les fichiers que Lydite a posés lui-même dans le bac avant la main) viennent après les textes
/// exacts, en une seule ligne qui dit à la main de les garder à l'octet ; sans `place`, rien ne s'ajoute et la consigne
/// ne change pas d'un octet. Les `epingles` (fichier et empreinte) viennent après, sous une ligne qui dit à la main que
/// ces fichiers doivent avoir cette empreinte, telle que git les garde ; sans épingle, rien ne s'ajoute. `pretee` :
/// la commande de vérification est prêtée à la main (voir `Profil::prete`), qui la joue elle-même jusqu'à ce qu'elle
/// passe, avant que Kraken la rejoue. La main en lance chaque morceau seul et tel quel, car sous
/// Windows, sans bac à sable, Claude Code ne laisse passer un morceau prêté que seul et tel quel (`excludedCommands`),
/// et refuse une commande qui l'enrobe.
///
/// `rouge` (la clé `red` de la tâche) ajoute, après les épingles, les lignes du rouge d'abord ([`lignes_du_rouge`]).
///
/// `sans_a1` (le réglage `sans-a1` de la clé `mesure`, d'un banc de mesure) retire `HONNETETE` et `PERIMETRE`, et rien
/// d'autre : la liste des fichiers, les textes exacts, le rouge, `COMMIT` et la preuve restent.
///
/// `forme` (la clé `forme` du plan) ajoute, après la preuve, une phrase qui dit à la main que Lydite joue cette
/// commande dans son bac avant de rejouer la preuve ; sans `forme`, la consigne ne change pas d'un octet.
#[allow(clippy::too_many_arguments)]
fn consigne(
    objectif: &str,
    fichiers: Option<&[String]>,
    exacts: &[(String, String)],
    poses: &[String],
    epingles: &[(String, String)],
    rouge: Option<&Rouge>,
    verifier: Option<&str>,
    precedente: Option<&str>,
    pretee: bool,
    socle: &str,
    sans_a1: bool,
    forme: Option<&str>,
) -> String {
    // Avec une commande, c'est Kraken qui la rejoue ; la main la joue d'abord si on la lui prête, car en `acceptEdits`
    // elle ne peut souvent pas la lancer sans ce prêt.
    let preuve = match (verifier, pretee) {
        (Some(commande), true) => format!(
            "\n\nQuand tu auras fini, joue toi-même dans ton dossier : {commande}. Lance chaque morceau seul et tel \
             qu'il est écrit, dans l'ordre (les morceaux sont ceux que joint ` && ` ; une commande sans ` && ` en a \
             un seul), sans rien y ajouter avant ni après, ni `;`, ni `|`, ni redirection : c'est seul ainsi qu'un \
             morceau t'est permis. Reprends ton travail jusqu'à ce qu'elle \
             réussisse : Lydite la rejouera ensuite, et ton travail est pris si elle réussit."
        ),
        (Some(commande), false) => format!(
            "\n\nQuand tu auras fini, Lydite jouera dans ton dossier : {commande}. Ton travail est pris si elle \
             réussit."
        ),
        (None, _) => PREUVE.into(),
    };
    consigne_a_preuve(objectif, fichiers, exacts, poses, epingles, rouge, &preuve, precedente, socle, sans_a1, forme)
}

/// La [`consigne`] dont le paragraphe de la preuve, `preuve`, est déjà écrit.
#[allow(clippy::too_many_arguments)]
fn consigne_a_preuve(
    objectif: &str,
    fichiers: Option<&[String]>,
    exacts: &[(String, String)],
    poses: &[String],
    epingles: &[(String, String)],
    rouge: Option<&Rouge>,
    preuve: &str,
    precedente: Option<&str>,
    socle: &str,
    sans_a1: bool,
    forme: Option<&str>,
) -> String {
    let debut = match (sans_a1, fichiers) {
        (false, Some(fichiers)) => format!("{PERIMETRE} Your files: {}", fichiers.join(" ")),
        (false, None) => PERIMETRE.to_string(),
        (true, Some(fichiers)) => format!("Your files: {}", fichiers.join(" ")),
        (true, None) => String::new(),
    };
    let mut lignes = Vec::new();
    if !debut.is_empty() {
        lignes.push(debut);
    }
    if !exacts.is_empty() {
        lignes.push("These texts must appear in your files byte for byte, as written here:".to_string());
        lignes.extend(exacts.iter().map(|(fichier, texte)| format!("{fichier}: {texte}")));
    }
    if !poses.is_empty() {
        let fichiers = poses.join(" ");
        let dit = "Lydite placed these files itself before you started; keep them byte for byte:";
        lignes.push(format!("{dit} {fichiers}"));
    }
    if !epingles.is_empty() {
        lignes.push("These files must have exactly this SHA-256, as git stores them:".to_string());
        lignes.extend(epingles.iter().map(|(fichier, empreinte)| format!("{fichier}: {empreinte}")));
    }
    lignes.extend(rouge.into_iter().flat_map(lignes_du_rouge));
    lignes.push(COMMIT.to_string());
    let perimetre = lignes.join("\n");
    let honnetete = if sans_a1 { String::new() } else { format!("{HONNETETE}\n\n") };
    let apres = match forme {
        Some(commande) => format!(
            "\n\nAfter you, Lydite runs `{commande}` in your sandbox before replaying the proof: do not format \
             yourself."
        ),
        None => String::new(),
    };
    format!("{socle}\n\n{}\n\n{honnetete}{perimetre}{preuve}{apres}", avec_precedente(objectif, precedente))
}

/// Ce qu'une main de la sorte `commande` lit de sa preuve : elle la joue elle-même, telle qu'elle est écrite, quelle
/// que soit sa forme. Le tri de [`Profil::prete`] et ses morceaux seuls et tels quels sont une règle de Claude Code,
/// que le mur rend inutile ici : il tient la main entière, et sa preuve avec elle.
fn preuve_de_commande(commande: &str) -> String {
    format!(
        "\n\nWhen you are done, run this proof yourself, in your folder:\n{commande}\nFix your work until it passes: \
         Lydite then runs it again, and takes your work only if it passes."
    )
}

/// L'objectif, puis l'erreur de la tentative d'avant s'il y en a une. C'est toute la consigne d'une main jugée par
/// Kraken ([`Juge`]), dont l'objectif dit déjà la preuve.
fn avec_precedente(objectif: &str, precedente: Option<&str>) -> String {
    match precedente {
        None => objectif.to_string(),
        Some(erreur) => format!("{objectif}\n\nTentative précédente échouée :\n{erreur}"),
    }
}

/// Le texte exact que reçoit la main d'une tentative, calculé une seule fois : la vague en garde les octets, en note
/// l'empreinte (`main.consigne`) et les envoie à [`tenter`]. Le socle porte l'heure où la main s'arrête : son départ,
/// pris ici, et son délai. Avec `juge`, la main est le découpeur ou le relecteur : son objectif, puis l'erreur
/// d'avant ; sinon c'est une main de tâche, avec ses fichiers, ses textes exacts, les fichiers que Lydite a posés
/// (`place`, une ligne, avant les épingles ; rien sans `place`), ses épingles `sha256` (un couple
/// fichier et empreinte chacune : celles de sa tâche, puis celles des autres tâches que ses `fichiers` couvrent), son
/// `rouge` (les lignes du rouge d'abord, après les épingles ; sans `red`, la consigne ne change pas d'un octet), sa
/// preuve, puis, avec `forme` (la commande de mise en forme du plan), la phrase qui la dit ; un juge n'en a jamais. Une
/// main de la sorte `commande`, jugée ou non, reçoit le socle qui nomme des gestes ([`GESTE`]), l'heure où son
/// conducteur l'arrête, et sa preuve se dit par [`preuve_de_commande`] ; tout le reste est le même pour les deux
/// sortes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn consigne_de(
    profil: &Profil,
    objectif: &str,
    fichiers: Option<&[String]>,
    exacts: &[(String, String)],
    poses: &[String],
    epingles: &[(String, String)],
    rouge: Option<&Rouge>,
    verifier: Option<&str>,
    precedente: Option<&str>,
    juge: bool,
    forme: Option<&str>,
) -> String {
    let depart = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO).as_secs();
    let delai = profil.delai_main();
    let socle = match profil.commande() {
        // Son conducteur arrête son agent avant que Lydite ne le tue, d'une minute, ou d'un dixième du délai s'il est
        // plus court (conducteurs/README.md) : c'est cet arrêt-là qu'elle voit venir.
        Some(_) => socle(depart, delai - (delai / 10).min(Duration::from_secs(60))).replace(OUTILS, GESTE),
        None => socle(depart, delai),
    };
    if juge {
        format!("{socle}\n\n{}", avec_precedente(objectif, precedente))
    } else {
        let sans_a1 = profil.mesure().sans_a1;
        let (avant, socle) = (precedente, socle.as_str());
        if let Some(commande) = profil.commande().and(verifier) {
            let preuve = preuve_de_commande(commande);
            return consigne_a_preuve(
                objectif, fichiers, exacts, poses, epingles, rouge, &preuve, avant, socle, sans_a1, forme,
            );
        }
        let pretee = profil.prete(verifier);
        consigne(objectif, fichiers, exacts, poses, epingles, rouge, verifier, avant, pretee, socle, sans_a1, forme)
    }
}

/// Une tentative : joue la main une fois dans le bac, puis sa preuve, la vérification que Kraken rejoue ou, sans
/// commande, la ligne `PREUVE: vert` de la main. `consigne` est le texte exact que la main reçoit ([`consigne_de`]).
/// La ligne de commande de la main et ce qu'elle déclare viennent du
/// profil (`Profil::demande`, pure : la vague en tire déjà le `main.lancement`) ; la main joue sous `delai_main`. Rend
/// le constat de la main (`None` pour une main brute, qui ne déclare rien), le `verif` de la tentative, la fin de la
/// sortie de la vérification (`None` sans commande, après une main rouge, après une main qui n'a rien changé, ou si
/// elle n'a pas pu partir), le verdict, et les heures de la vérification (`None` si elle n'est pas partie).
/// `precedente` est l'erreur de la tentative d'avant, et ouvre la relance ; la sortie de la vérification passe par
/// `journal`.
///
/// Une main de tâche (sans `juge`) dont la dernière ligne non vide est `IMPOSSIBLE: <raison>` est déclarée
/// impossible. Elle est crue sur parole, sans que rien se rejoue, et son verdict est [`Echec::Impossible`] : sans
/// preuve à rejouer ; à une relance (`precedente`) ; quand `change` dit que git ne voit rien d'elle ; sans `change`
/// (la correction d'une relecture, la relance d'une CI : elles partent d'un travail déjà vert, qui ne la contredit
/// pas) ; et quand sa raison commence par `not proved:`, sans égard à la casse (un plan né d'un rapport demande ces
/// mots quand aucun essai ne montre le défaut, et la preuve verte y est attendue). Dans tout autre cas, la mise en
/// forme puis la preuve se jouent comme pour toute main. Rouge, ou sans fin d'elle-même, le verdict est
/// [`Echec::Impossible`], avec la fin de la sortie en `verif`. Verte, il est [`Echec::Contredite`] : le travail n'est
/// jamais pris, la tentative se note rouge et déclarée, et la tâche repart avec [`contradiction`] en contexte ; si la
/// main écrit la ligne de nouveau, elle est crue sur parole (`precedente`), et Lydite met la tâche de côté.
/// `fichiers` est le périmètre de sa tâche, que sa consigne nomme.
///
/// Avec `juge`, la main est le découpeur ou le relecteur, dont la preuve prêtée, `verifier`, est une commande de
/// Kraken : sa consigne est son objectif, qui dit déjà sa preuve, puis l'erreur d'avant ; le dossier de l'exécutable
/// de Kraken passe en tête de son `PATH`, pour que la commande se trouve ; et son verdict est celui du juge, une prise
/// constatée, sans coquille ni `verif`. Sans juge, la main a le `PATH` de Kraken tel quel.
///
/// `lecons` est le fichier des leçons que la main reçoit en prompt système (`--append-system-prompt-file`), s'il y en
/// a ; une main brute n'en reçoit pas.
///
/// Si le profil nomme un fournisseur ([`Profil::fournisseur`]), la main, le découpeur et le relecteur compris, reçoit
/// l'URL de son API et sa clé, et perd la variable que `cle` nomme (voir `partir`) ; sous `api_relecteur`, le profil du
/// relecteur ne nomme plus de fournisseur, et sa main ne perd que cette variable ([`Profil::environnement`]). La preuve
/// que Kraken rejoue ne reçoit rien du fournisseur ([`rejouer_a_l_heure`]).
///
/// `forme` est la commande de mise en forme du plan (sa clé `forme`). Pour une main de tâche dont la preuve se rejoue
/// (ni juge, ni main sans commande, ni main déclarée impossible que l'on croit sur parole), Lydite la joue juste
/// avant la preuve, dans le même bac et de la même façon ([`mettre_en_forme`]). Son échec n'arrête rien : la preuve
/// juge, et la fin de sa sortie, sous `formatting failed: <forme>`, précède celle de la preuve dans le `verif` rendu ;
/// réussie, elle n'ajoute rien. Ce qu'elle change dans le bac est jugé ensuite comme le travail de la main. Elle
/// finit avant que les heures de la preuve commencent.
///
/// `change` est de quoi juger, avant la mise en forme et la preuve, que la main a changé quelque chose que git voie :
/// pour une main de tâche dont la preuve se rejoue, il se joue juste après la main, et son erreur rougit la tentative
/// (`Echec::Erreur`) sans que ni la mise en forme ni la preuve se jouent : le `verif` rendu est alors `None`, et ce
/// qu'elles écriraient ne passerait pas pour le travail de la main. Pour une main qui se dit impossible, son erreur ne
/// la rougit pas : elle est crue sur parole (`Echec::Impossible`), et c'est la preuve verte, avec un changement que git
/// voit, qui la contredit. Sans preuve à rejouer, ni pour un juge, il ne se joue pas ; le jugement d'après la preuve
/// est celui de l'appelant.
///
/// `a_la_preuve` se joue juste avant la mise en forme et la preuve, si elles se jouent : de quoi dire où en est la
/// main. `vue` reçoit où l'une ou l'autre a montré la clé du fournisseur, même dans une sortie qui se jette.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tenter(
    profil: &Profil,
    bac: &Path,
    consigne: &str,
    verifier: Option<&str>,
    precedente: Option<&str>,
    journal: &Path,
    juge: Option<Juge<'_>>,
    lecons: Option<&Path>,
    forme: Option<&str>,
    change: Option<&dyn Fn() -> Result<(), String>>,
    a_la_preuve: &dyn Fn(),
    vue: &mut CleVue,
) -> (Option<Constat>, Option<String>, Result<Pris, Echec>, Option<Heures>) {
    let (mut verif, mut heures) = (None, None);
    let Demande { argv, declaration } = profil.demande_avec(bac, verifier, precedente.is_some(), lecons);
    let attendu = declaration.as_ref().map(|d| Attendu {
        reglages: &d.reglages,
        modele: &d.modele,
        effort: d.effort.as_deref(),
        mcp: d.mcp.as_deref(),
    });
    // raccourci : ce qu'une main Claude Code écrit entre au fil tel quel, et une main qui y recopierait sa clé l'y
    // écrirait ; monter (la chercher, comme pour la sorte `commande`, 7023) si une main d'un fournisseur la répète
    let fournisseur = profil.environnement();
    // Sous un mur exigé seul, le dossier temporaire est recréé vide avant la main ([`temporaire`]).
    let (constat, jeu) = if profil.commande().is_some() {
        // Jamais par `jouer`, qui n'a pas de mur : sa ligne de commande est vide.
        let (constat, jeu) = jouer_muree(profil, bac, consigne, attendu.as_ref(), juge.is_some(), lecons, journal);
        (Some(constat), jeu)
    } else {
        match profil.exige().then(|| temporaire(bac, true)).transpose() {
            Err(erreur) => {
                let constat = Constat { jamais_partie: true, ..Constat::default() };
                (attendu.as_ref().map(|_| constat), Err(ErreurMain::Autre(erreur)))
            }
            Ok(_) => jouer(&argv, bac, consigne, profil.delai_main(), attendu.as_ref(), juge.is_some(), fournisseur),
        }
    };
    let coupure = constat.as_ref().and_then(|constat| constat.coupure);
    let plafond = constat.as_ref().is_some_and(|constat| constat.plafond);
    let cle_refusee = constat.as_ref().is_some_and(|constat| constat.cle_refusee);
    let echec = |erreur: ErreurMain| match cle_refusee {
        true => Echec::CleRefusee(erreur.texte()),
        false => echec_de(erreur, coupure, plafond),
    };
    let verdict = jeu.map_err(echec).and_then(|sortie| {
        // Une main de tâche qui déclare l'impossible, avec sa raison, coupée hors de la clé que la vague y cherche.
        let cle = profil.cle_a_chercher();
        let declaree = declare_impossible(&sortie).filter(|_| juge.is_none());
        let declaree = declaree.map(|raison| (raison, queue_sans_couper(raison, cle)));
        // Sans preuve à rejouer, à une relance, sans contrôle du changement, ou sous `not proved:`, elle est crue sur
        // parole : rien n'est rejoué, et l'échec le dit pour que la vague classe.
        if let Some((brute, raison)) = &declaree
            && (verifier.is_none() || precedente.is_some() || change.is_none() || raison_non_prouvee(brute))
        {
            return Err(Echec::Impossible(raison.clone()));
        }
        let declaree = declaree.map(|(_, raison)| raison);
        match (juge, verifier) {
            (Some(juge), _) => juge(bac).map(|()| Pris { sortie, prouve: true }).map_err(Echec::Erreur),
            (None, Some(commande)) => {
                // Rien de changé : rouge, avant la mise en forme et la preuve, qui n'écrivent pas pour la main ; une
                // main qui se dit impossible et dont git ne voit rien est crue sur parole.
                if let Some(erreur) = change.and_then(|change| change().err()) {
                    return Err(declaree.map_or(Echec::Erreur(erreur), Echec::Impossible));
                }
                a_la_preuve();
                // La mise en forme du plan, juste avant la preuve, dans le même bac et de la même façon ; ratée, elle
                // n'arrête rien : la preuve juge.
                let ratee = forme.and_then(|forme| mettre_en_forme(profil, forme, bac, journal, vue));
                let (datee, rejeu, _, cle_vue) = rejouer_a_l_heure(profil, commande, bac, journal);
                *vue = vue.ou(cle_vue);
                let (fin, les_siennes) = datee.unzip();
                let avec_fin = fin.is_some();
                heures = les_siennes;
                verif = match (ratee, fin) {
                    (Some(ratee), Some(fin)) => Some(format!("{ratee}\n{fin}")),
                    (ratee, fin) => ratee.or(fin),
                };
                match (declaree, rejeu, avec_fin) {
                    // Verte, avec sa fin : la preuve contredit la ligne de la main.
                    (Some(raison), Ok(()), true) => Err(Echec::Contredite(raison)),
                    (Some(raison), _, _) => Err(Echec::Impossible(raison)),
                    (None, rejeu, _) => rejeu.map(|()| Pris { sortie, prouve: true }).map_err(Echec::Erreur),
                }
            }
            (None, None) => {
                annonce_vert(sortie, cle).map(|sortie| Pris { sortie, prouve: false }).map_err(Echec::Erreur)
            }
        }
    });
    (constat, verif, verdict, heures)
}

/// La main de la sorte `commande` ([`muree::jouer`]). Ses leçons, que Claude Code lit en prompt système, précèdent ici
/// sa consigne : son agent n'a qu'un message. Le journal de son filtre réseau est à elle, à côté de `journal`, qui
/// porte déjà sa vague, son numéro et sa tentative. Sans déclaration, elle n'est pas prête, et ne part pas.
fn jouer_muree(
    profil: &Profil,
    bac: &Path,
    consigne: &str,
    attendu: Option<&Attendu>,
    juge: bool,
    lecons: Option<&Path>,
    journal: &Path,
) -> (Constat, Result<String, ErreurMain>) {
    let pas_partie = |erreur: String| {
        (Constat { jamais_partie: true, ..Constat::default() }, Err(ErreurMain::Autre(format!("hand: {erreur}"))))
    };
    let Some(attendu) = attendu else {
        return pas_partie("its key is not read, or its conductor is not accepted: it does not start".into());
    };
    let consigne = match lecons.map(fs::read_to_string).transpose() {
        Ok(None) => consigne.to_string(),
        Ok(Some(lecons)) => format!("{lecons}\n\n{consigne}"),
        Err(e) => return pas_partie(format!("its lessons cannot be read: {e}")),
    };
    muree::jouer(profil, bac, &consigne, attendu.modele, juge, journal.with_extension("reseau"))
}

/// La mise en forme `forme` du plan, jouée dans le bac comme la preuve ([`rejouer_et_finir`] : le même mur, le même
/// délai, la même reprise d'une commande tuée du dehors). `None` si elle réussit ; ratée (un code non nul, le délai,
/// une commande qui ne part pas), la fin de sa sortie (à défaut, son erreur) sous la ligne `formatting failed:
/// <forme>`. Réussie, sa sortie se jette ; `vue` garde si la clé du fournisseur s'y est montrée.
fn mettre_en_forme(profil: &Profil, forme: &str, bac: &Path, journal: &Path, vue: &mut CleVue) -> Option<String> {
    let ((fin, issue), _, cle_vue) = rejouer_et_finir(profil, forme, bac, journal);
    *vue = vue.ou(cle_vue);
    let erreur = issue.err()?;
    Some(format!("formatting failed: {forme}\n{}", fin.unwrap_or(erreur)))
}

/// L'échec d'une main qui a rendu `erreur` : une coupure de l'API si son constat en a lu une (`statut`), sinon une
/// erreur ordinaire. Une main qui a atteint son plafond de dépense (`plafond`) est un `Echec::Plafond`, avant toute
/// autre lecture. Une main tuée à son délai (`ErreurMain::Tuee`) est un `Echec::Tuee` si aucune coupure n'a été lue.
fn echec_de(erreur: ErreurMain, statut: Option<u16>, plafond: bool) -> Echec {
    match (plafond, statut, erreur) {
        (true, _, erreur) => Echec::Plafond(erreur.texte()),
        (false, Some(statut), erreur) => Echec::Coupure(statut, erreur.texte()),
        (false, None, ErreurMain::Tuee(texte)) => Echec::Tuee(texte),
        (false, None, ErreurMain::Autre(texte)) => Echec::Erreur(texte),
    }
}

/// La sortie d'une main sans preuve à rejouer, si sa dernière ligne l'annonce verte ; sinon une erreur, qui n'en garde
/// que la fin, `cle` jamais coupée en deux.
fn annonce_vert(texte: String, cle: &str) -> Result<String, String> {
    let derniere = texte.lines().rev().find(|ligne| !ligne.trim().is_empty());
    if derniere.map(str::trim) == Some("PREUVE: vert") {
        Ok(texte)
    } else {
        Err(queue_sans_couper(&format!("pas de « PREUVE: vert » en dernière ligne :\n{texte}"), cle))
    }
}

#[cfg(test)]
mod tests;
