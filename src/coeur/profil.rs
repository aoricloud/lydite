//! Le profil d'une main : sa sorte, son modèle, ce qu'on lui prête et ce qu'on lui ferme, et le temps qu'on lui laisse.
//! C'est un fichier du dossier de Kraken, que l'humain écrit puis accepte (`lydite accepter <nom>`), et que son
//! empreinte garde avant chaque lancement. Aucun budget : il rendrait la main sous-productive. Un plafond de dépense
//! par main (`plafond`), non un budget : haut par défaut, il ne bride pas une main normale ; il arrête une main qui
//! s'emballe et rend la décision à l'humain.
//!
//! Le format :
//!
//! - Le fichier est `<dossier de Kraken>/profils/<nom>.profil`, le nom en `[A-Za-z0-9_-]`, hors du dépôt visé. Seul un
//!   fichier absent laisse place au profil intégré du même nom (`claude`).
//! - Il se lit en UTF-8, un BOM de tête et le `\r` des fins de ligne tolérés. Une ligne vaut `clé = valeur`, coupée au
//!   premier `=`, les blancs ôtés autour de la clé et de la valeur ; une ligne blanche, ou dont le premier caractère
//!   non blanc est `#`, ne dit rien.
//! - Chaque clé s'écrit une fois au plus, et sa valeur n'est ni vide ni en `-` (elle n'en commence pas). `outils`,
//!   `reseau` et `lecture` sont des listes à virgules, des blancs tolérés autour de chaque élément, qui suit la même
//!   règle.
//! - Les clés, et aucune autre, `budget` compris :
//!   - `sorte`, la seule que tout profil donne : `claude`, une main Claude Code, ou `commande`, une main qui n'est pas
//!     Claude Code, et qui en demande d'autres (voir plus bas) ;
//!   - `programme` : un nom nu, que le système cherche, ou un chemin absolu ; par défaut `LYDITE_CLAUDE`, sinon
//!     `claude` ;
//!   - `conducteur`, de la sorte `commande` seulement : le chemin absolu du script que `programme`, un Python, fait
//!     tourner (`<programme> -I <conducteur>`) ;
//!   - `modele`, et `relance` pour la seconde tentative : `sonnet` par défaut, en `[a-z0-9.-]`, un alias (`sonnet`,
//!     `haiku`, `opus`) ou un nom complet (`claude-sonnet-5-5`) ;
//!   - `decoupeur` : le modèle de la main qui découpe un objectif (`--decouper`), pour ses deux tentatives : `opus` par
//!     défaut, dans le domaine de `modele` ;
//!   - `relecteur` : le modèle de la main qui relit le travail des tâches critiques d'une vague, pour ses deux
//!     tentatives : `opus` par défaut, dans le domaine de `modele`. La main qui corrige ses remarques bloquantes prend
//!     `relance` ;
//!   - `effort` (la main), `effort_relance` (sa relance, et la main qui corrige les remarques d'une relecture),
//!     `effort_decoupeur` et `effort_relecteur` : l'effort de Claude Code de chaque rôle, facultatifs, un de `low`,
//!     `medium`, `high`, `xhigh`, `max` (sinon refus de profil). Posé, il devient `--effort <valeur>` dans l'argv de la
//!     main, et le constat vérifie que Claude Code l'applique ; sans clé, Claude Code prend son défaut, que
//!     `lydite profil` dit. Le profil intégré n'en pose aucun ;
//!   - `efforts_permis` : les efforts qu'un plan peut demander à une tâche (`effort :`), une liste à virgules de
//!     valeurs de `low`, `medium`, `high`, `xhigh`, `max`. Sans la clé, tout effort est permis. Un effort de tâche
//!     hors de la liste est le refus 6033 au lancement, avant toute main ; les clés `effort*` du profil ne s'y
//!     jugent pas ;
//!   - `api` et `cle`, ensemble ou pas du tout : le fournisseur d'une main qui parle à une autre API que celle
//!     d'Anthropic, au format d'Anthropic. `api` est l'URL de l'API, en `https://` : un hôte en `[A-Za-z0-9.-]`, puis
//!     un port et un chemin facultatifs, le chemin en `[A-Za-z0-9._~/-]`, ni identifiants ni requête. `cle` est le
//!     *nom* de la variable d'environnement de Kraken qui tient la clé, en `[A-Z0-9_]`, jamais la clé elle-même :
//!     l'empreinte du profil porte ce nom, jamais la valeur. Au lancement, la variable est posée et non blanche
//!     ([`Profil::fournir`]), sinon la main ne part pas. Une faute est le refus 6027. À la lecture du profil, il ne
//!     reprend jamais la valeur d'une de ces lignes, pas plus que le 6009 d'une ligne vide, en `-` ou redite ; au
//!     lancement, il nomme la variable et l'hôte de `api` sous `sorte = claude`, ni l'un ni l'autre sous `sorte =
//!     commande`. Seule la main reçoit le fournisseur,
//!     `ANTHROPIC_BASE_URL` et `ANTHROPIC_API_KEY`, un `ANTHROPIC_AUTH_TOKEN` hérité retiré : sa preuve n'a ni ces deux
//!     variables ni celle que `cle` nomme. Le fil note l'hôte de `api` à chaque lancement. Le mur, les réglages et les
//!     règles de la main ne changent pas ;
//!   - `api_relecteur`, avec `api` et `cle` seulement, de seule valeur `anthropic` : le relecteur (ses deux
//!     tentatives, à la première relecture comme à la seconde) parle chez Anthropic, sous la connexion Claude Code de
//!     l'humain, comme la main d'un profil sans `api` ; `relecteur` nomme alors un modèle de Claude. Sa main ne reçoit
//!     ni `ANTHROPIC_BASE_URL` ni `ANTHROPIC_API_KEY`, garde un `ANTHROPIC_AUTH_TOKEN` hérité, mais ne reçoit pas la
//!     variable que `cle` nomme : la clé du fournisseur ne va qu'aux mains qui lui parlent. Le fil ne note pas de
//!     fournisseur pour elle, son usage se compte au forfait sous l'abonnement, et un quota ne lui demande pas de
//!     `prix`. Les mains des tâches, leur relance, la main qui corrige une relecture et le découpeur restent chez le
//!     fournisseur. Seule, c'est le refus 6027 ;
//!   - `prix`, avec `api` seulement : le prix des modèles chez ce fournisseur, une liste à virgules, un élément par
//!     modèle : son nom, dans le domaine de `modele`, puis de deux à quatre décimaux positifs, le prix d'un million de
//!     jetons d'entrée, de sortie, de cache lu, de cache écrit, en dollars, six décimales au plus
//!     (`prix = deepseek-flash 0.15 0.60 0.015`). La sortie contient déjà la réflexion, qui n'a pas de prix à elle.
//!     Sans prix du cache lu, le cache lu se compte au prix d'entrée ; sans prix du cache écrit, le cache écrit
//!     aussi. Un modèle redit, plus de cinq mots ou un nombre mal formé est un refus de profil. Un prix, non un
//!     budget : [`Profil::prix`] le rend en [`Prix`], en micro-dollars par million de jetons ;
//!   - `outils` : les sortants que le profil ouvre, chacun un nom de `SORTANTS` ou `mcp__<serveur>` (le serveur en
//!     `[A-Za-z0-9_-]`), ce dernier avec `mcp` seulement ;
//!   - `mcp` : une configuration MCP, un objet JSON sur la ligne, sans clé redite, qui porte l'objet `mcpServers`,
//!     dont les clés nomment les serveurs : passé tel quel à `--mcp-config` ;
//!   - `mur`, le bac à sable de Claude Code : `exige` (par défaut, Windows compris), `demande` ou `natif`.
//!     Sous un mur demandé, les commandes de la main peuvent tourner hors du bac à sable de Claude Code, y voient la
//!     clé du fournisseur, et la preuve se rejoue hors du mur ; `demande` ne vaut que si un profil l'écrit. Le profil
//!     intégré écrit `mur = exige`. Sous `exige`, la preuve se rejoue dans srt. `natif` exige le mur de même, et la
//!     preuve se rejoue dans le mur que Lydite tient lui-même, bubblewrap et `lydite-reseau`, au lieu de srt : Linux
//!     seul, il demande bubblewrap et `lydite-reseau`. Les commandes d'une main Claude Code restent sous le bac à
//!     sable de Claude Code, et ses réglages sont les mêmes à l'octet sous `exige` et sous `natif` ;
//!   - `reseau` : les domaines que la main joint, en `[A-Za-z0-9.-]`, sans joker ni port : chacun se joint sur tous ses
//!     ports. Un domaine n'a pas de partie vide (ni point en tête, ni deux points de suite) : le filtre réseau ne
//!     partirait pas. La machine elle-même (`localhost`, un nom en `.localhost`, une adresse en `127.` ou en `0.`) ne
//!     s'y nomme pas ;
//!   - `lecture` : ce que les commandes de la main lisent hors du bac, des chemins absolus ou en `~/…`, sans barre de
//!     plus après `~/` ([`double_barre`]), sans `..` ni joker (`* ? [ ] { }`), qui ne recouvrent ni le dossier de
//!     Kraken ni un dossier de connexion de Claude (`CLAUDE_CONFIG_DIR`, le `.claude` du dossier
//!     personnel) : ni l'un d'eux, ni un de ses ancêtres, ni un chemin sous lui. Il en va de même des dossiers
//!     de gh : celui de `GH_CONFIG_DIR`, sinon `$XDG_CONFIG_HOME/gh`, et `~/.config/gh` ;
//!   - `proteges` : les chemins du dépôt visé qu'aucune main ne change, une liste à virgules : chacun un fichier, ou
//!     un dossier fini par `/`, relatif à la racine du dépôt et de la forme des `fichiers` d'une tâche (voir
//!     `plan::hors_forme` : ni absolu, ni `..`, ni sous `.git/` ou `.claude/`), sans `( ) * ? [ ] { }` ni guillemet
//!     (un joker est refusé). Un chemin protégé l'emporte sur les `fichiers` d'une tâche : le réglage de la main
//!     refuse son édition, et un changement par une commande rougit la tentative puis refuse la tâche au gel (7018).
//!     Clé ou non, ce qui commande des agents est toujours protégé, à toute profondeur ([`PROTEGES_D_OFFICE`] :
//!     `AGENTS.md`, les leçons de `.agents/skills/`...) : aucune clé ne l'ouvre à une main. La main ne commite pas :
//!     son réglage refuse `git commit`, que Lydite fait au gel ;
//!   - `mesure` : un ou deux réglages d'un banc de mesure, jamais d'une vraie vague, parmi `sans-lecture` (le prompt
//!     système garde le bloc des leçons, mais pas la consigne de lecture) et `sans-a1` (la consigne d'une main de
//!     tâche perd ses deux phrases fixes d'honnêteté et de périmètre). Une autre valeur, ou un réglage redit, est un
//!     refus de profil. Le fil les note (`main.consigne.mesure`) et le reçu les dit : « Measurement: <réglages>. » ;
//!   - `delai_main` (3600 par défaut) et `delai_preuve` (300), en secondes, des entiers positifs : au premier, Kraken
//!     tue la main ; au second, la preuve qu'il rejoue ;
//!   - `plafond` (20 par défaut) : le plafond de dépense de chaque main, en dollars, un décimal positif de deux
//!     décimales au plus (`plafond = 7.5`). Chaque main Claude reçoit `--max-budget-usd <plafond>` : passé le plafond,
//!     Claude Code l'arrête, et sa tâche est refusée sans relance (7019). Un plafond, non un budget : haut, il ne
//!     bride pas une main normale ; il arrête une main qui s'emballe, sous-agents compris, et rend la décision à
//!     l'humain. Une valeur nulle, négative ou mal formée est un refus de profil.
//! - La sorte `commande` décrit une main qui n'est pas Claude Code, chez le fournisseur de son choix. Dans cette
//!   version, Lydite la lit, l'accepte, la montre, essaie son conducteur (`lydite doctor`) et éprouve un plan sous
//!   elle : aucune main de cette sorte ne part
//!   (6042, `mener::preparer`). Elle n'a aucun défaut de Claude Code : elle donne toujours `programme`, `conducteur`,
//!   `api`, `cle`, `modele`, `prix`, `plafond` et `mur = natif`, sinon c'est le refus 6010, qui les dit tous d'un
//!   coup. `relance` et `relecteur` valent `modele` quand ils se taisent, et le découpeur aussi. Un modèle s'y écrit
//!   en `[A-Za-z0-9._:/-]`, comme son fournisseur le donne, et chacun de ceux que le profil nomme a son `prix`, qui
//!   n'est jamais nul à la fois à l'entrée et à la sortie : le plafond et le quota n'y compteraient presque rien. Les
//!   clés de Claude Code (`outils`, `mcp`, `api_relecteur`, `decoupeur`, les efforts) y sont refusées. L'hôte de `api`
//!   est un nom, ni une adresse IP ni la machine elle-même, et `reseau` ne nomme ni adresse IP ni cet hôte : la
//!   preuve, qui rejoue ce que la main a écrit, joindrait le fournisseur. La ligne de commande de sa main reste vide
//!   ([`Profil::demande_avec`]), Lydite ne lui pose ni `ANTHROPIC_BASE_URL` ni `ANTHROPIC_API_KEY`, et la variable que
//!   `cle` nomme est retirée de sa main comme de la preuve, qui ne reçoit d'ailleurs que des variables nommées
//!   (`branchements::natif`). Cette main tiendra la clé de son fournisseur et parlera
//!   au réseau : le texte d'un tiers n'a rien à y faire, ni les clés d'un autre agent, et un effort est un réglage de
//!   Claude Code, qu'elle ignorerait en silence. Sous cette sorte, Lydite refuse donc le découpage d'un objectif et
//!   d'une issue (6042), un plan écrit d'un rapport (`report`, 6042), un `effort` de tâche (6033), et une `lecture`
//!   dont un chemin est un fichier de clés, `.env` ou `auth.json`, ou en porte un à sa racine (6009) ; un dossier nommé
//!   `.env` n'en est pas un.
//! - L'empreinte d'un profil est le SHA-256 des octets de son fichier. `lydite accepter <nom>` l'écrit dans
//!   `<dossier de Kraken>/profils/<nom>.empreinte`, en 64 hexadécimaux minuscules ; `lydite lancer` refuse un profil
//!   dont l'empreinte n'est pas celle-là. Le profil intégré a l'empreinte de son texte, et s'accepte comme un fichier :
//!   `lydite accepter claude` l'écrit au même chemin, et le lancement le refuse sans cet accord (6011) ou si le texte
//!   intégré de ce binaire a changé depuis (6012). Le programme désigné n'est pas empreint, pas plus que le mur : ce
//!   sont des briques externes.
//! - Sous la sorte `commande`, l'accord couvre aussi le contenu du conducteur, qui recevra la clé : `lydite accepter
//!   <nom>` écrit le SHA-256 de ses octets dans `<nom>.conducteur.empreinte`, à côté de l'empreinte du profil, qui ne
//!   change pas, ou dit que ce fichier ne se lit pas, et n'est donc pas accepté. `lydite launch` refuse un conducteur
//!   sans cet accord (6011), ou changé depuis (6012). L'accord ne couvre que ce fichier : ni ce qu'il charge lui-même,
//!   ni `programme`.
//!
//! ```text
//! # La main des corrections : Opus, Sonnet à la relance, le mur exigé.
//! sorte = claude
//! modele = opus
//! relance = sonnet
//! mur = exige
//! reseau = docs.exemple.test, paquets.exemple.test
//! lecture = ~/.cargo/bin, ~/.cargo/registry, ~/.cargo/git, ~/.rustup
//! delai_main = 1800
//! ```

use std::ffi::OsString;
use std::net::Ipv4Addr;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use crate::coeur::empreinte::{hex, sha256};
use crate::coeur::erreur::{Code, Refus};
use crate::coeur::fil::lot;
use crate::coeur::fil::{Evenement, Mur};
use crate::coeur::json::{self, Json};
use crate::coeur::plan::hors_forme;
use crate::coeur::protocole::MODE_DES_EDITIONS;

/// Le fichier du fil dans le dossier de Lydite : `dossier.rs` l'écrit sous ce nom, et la règle `Edit` de la main le
/// ferme.
pub(crate) const FIL: &str = "fil.jsonl";
/// Le dossier des profils dans le dossier de Lydite : `dossier.rs` y range les profils, et la règle `Edit` de la
/// main le ferme.
pub(crate) const PROFILS: &str = "profils";
/// Le début du nom des réglages de srt du rejeu, `srt-<lot>.json`, que les règles `Read` et `Edit` de la main ferment.
pub(crate) const DEBUT_SRT: &str = "srt-";

/// Les délais d'un profil qui ne les dit pas : une heure pour la main, cinq minutes pour la preuve que Kraken rejoue.
const DELAI_MAIN: Duration = Duration::from_secs(3600);
const DELAI_PREUVE: Duration = Duration::from_secs(300);

/// Le plafond de dépense d'une main qui ne le dit pas, en centimes de dollar : 20 dollars.
const PLAFOND_MAIN: u64 = 2000;

/// Le profil `claude` intégré, au format du fichier. Sonnet, et non le défaut du compte (Opus) : `--model` s'écrit
/// toujours.
const INTEGRE: &str =
    "sorte = claude\nmodele = sonnet\nrelance = sonnet\nmur = exige\ndelai_main = 3600\ndelai_preuve = 300\n";

/// Les clés d'un profil, et aucune autre.
const CLES: [&str; 26] = [
    "sorte",
    "programme",
    "modele",
    "relance",
    "decoupeur",
    "relecteur",
    "effort",
    "effort_relance",
    "effort_decoupeur",
    "effort_relecteur",
    "efforts_permis",
    "api",
    "cle",
    "api_relecteur",
    "prix",
    "outils",
    "mcp",
    "mur",
    "reseau",
    "lecture",
    "proteges",
    "delai_main",
    "delai_preuve",
    "plafond",
    "mesure",
    "conducteur",
];

/// Les clés qu'un profil de la sorte `commande` ne donne pas : elles ne parlent qu'à Claude Code.
const DE_CLAUDE_CODE: [&str; 9] = [
    "outils",
    "mcp",
    "api_relecteur",
    "decoupeur",
    "effort",
    "effort_relance",
    "effort_decoupeur",
    "effort_relecteur",
    "efforts_permis",
];

/// Les clés qu'un profil de la sorte `commande` donne toujours, chacune avec la ligne qu'un refus montre.
const DE_COMMANDE: [(&str, &str); 8] = [
    ("programme", "programme = <name or absolute path>"),
    ("conducteur", "conducteur = <absolute path>"),
    ("api", "api = https://<host>/<path>"),
    ("cle", "cle = <NAME_OF_THE_VARIABLE>"),
    ("modele", "modele = <model>"),
    ("prix", "prix = <model> <input> <output>"),
    ("plafond", "plafond = <dollars>"),
    ("mur", "mur = natif"),
];

/// Les valeurs d'un effort, celles que Claude Code accepte pour `--effort`.
pub(crate) const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// Ce que `lydite profil` dit d'un effort que le profil ne pose pas.
pub(crate) const EFFORT_PAR_DEFAUT: &str = "Claude Code's default";

/// L'extension du fichier où `lydite accept` écrit l'empreinte du conducteur, à côté de `<nom>.profil`. Un nom que
/// personne ne donnerait à un script : le conducteur peut vivre dans ce dossier, et l'accord ne doit pas l'écraser.
pub(crate) const ACCORD_DU_CONDUCTEUR: &str = "conducteur.empreinte";

/// L'effort d'une main de la sorte `commande`, dont le profil n'en règle aucun.
pub(crate) const EFFORT_DE_COMMANDE: &str = "the agent's own";

/// Les clés dont la valeur est une liste à virgules.
const LISTES: [&str; 7] = ["prix", "outils", "reseau", "lecture", "proteges", "mesure", "efforts_permis"];

/// Les réglages de `mesure`, et aucun autre.
pub(crate) const SANS_LECTURE: &str = "sans-lecture";
pub(crate) const SANS_A1: &str = "sans-a1";

/// Les réglages d'un banc de mesure (clé `mesure`) : ce qu'une main ne reçoit pas. Jamais posés dans une vraie vague.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Mesure {
    /// Le prompt système garde le bloc des leçons, mais pas la consigne de lecture.
    pub(crate) sans_lecture: bool,
    /// La consigne d'une main de tâche perd `HONNETETE` et `PERIMETRE`.
    pub(crate) sans_a1: bool,
}

impl Mesure {
    /// Les réglages actifs, un par ligne (`main.consigne.mesure`), dans l'ordre `sans-lecture`, `sans-a1` ; vide si
    /// aucun n'est posé.
    pub(crate) fn texte(&self) -> String {
        let actifs = [(self.sans_lecture, SANS_LECTURE), (self.sans_a1, SANS_A1)];
        actifs.iter().filter(|(actif, _)| *actif).map(|(_, nom)| *nom).collect::<Vec<_>>().join("\n")
    }

    /// Les réglages d'une valeur de `mesure` (un ou deux, sans répétition), `None` si l'un est inconnu ou redit.
    fn lire(elements: &[&str]) -> Option<Mesure> {
        let mut mesure = Mesure::default();
        for element in elements {
            let pose = match *element {
                SANS_LECTURE => &mut mesure.sans_lecture,
                SANS_A1 => &mut mesure.sans_a1,
                _ => return None,
            };
            if std::mem::replace(pose, true) {
                return None;
            }
        }
        Some(mesure)
    }
}

/// Ce que la main ne lance jamais : `git commit`, que Lydite fait lui-même au gel. Les deux formes de préfixe des
/// règles de Claude Code, pour `Bash` comme pour `PowerShell`.
const COMMIT_REFUSE: [&str; 4] =
    ["Bash(git commit:*)", "Bash(git commit *)", "PowerShell(git commit:*)", "PowerShell(git commit *)"];

/// Ce que la main a d'office dans `permissions.allow` : ce qui, sinon, demanderait une permission dans son mode.
const PERMIS: [&str; 3] = ["Skill", "Workflow", "ExitPlanMode"];

/// Ce qui sort du bac, fermé par défaut par son nom nu dans `permissions.deny`, dans cet ordre : ce qui réveille une
/// main hors de Kraken, ce qui parle aux autres sessions de l'humain, ce qui publie ailleurs, ce qui demande à
/// l'humain, ce qui fait entrer du contenu extérieur. Un profil en ouvre par `outils`. Faits constatés (Claude Code
/// 2.1.312 sous Windows, 2.1.316 sous WSL) : un nom absent de la version ne cause ni erreur ni perte du
/// `--settings`, un nom présent retire l'outil de la session, et `Artifact` retire aussi `ArtifactComments` et
/// `ArtifactData`.
#[rustfmt::skip]
const SORTANTS: [&str; 19] = [
    "CronCreate", "CronDelete", "CronList", "ScheduleWakeup", "RemoteTrigger",
    "SendMessage", "ListAgents", "PushNotification",
    "SendUserFile", "Artifact", "ArtifactComments", "ArtifactData", "ArtifactCheck", "DesignSync", "SendToProject",
    "SendToProjectContext", "ShareOnboardingGuide",
    "AskUserQuestion",
    "WebSearch",
];

/// La correction du refus 6023 du dossier de Kraken.
const CHEMIN_A_REECRIRE: &str = "Pose LYDITE_DOSSIER à un chemin absolu qu'une règle de permission sait écrire : sous \
    Windows avec sa lettre de lecteur, et partout des noms sans parenthèse, joker, guillemet ni barre inverse ; puis \
    relance.";

/// La correction du refus 6023 du dossier de connexion de Claude que nomme `CLAUDE_CONFIG_DIR`.
const CONFIG_A_REECRIRE: &str = "Pose CLAUDE_CONFIG_DIR à un chemin absolu qu'une règle de permission sait écrire : \
    sous Windows avec sa lettre de lecteur, et partout des noms sans parenthèse, joker, guillemet ni barre inverse ; \
    puis relance.";

/// La correction du refus 6023 du dossier de configuration de gh, que nomme `GH_CONFIG_DIR` ou `XDG_CONFIG_HOME`.
const GH_A_DEPLACER: &str = "Déplace le dossier de configuration de gh à un chemin absolu qu'une règle de \
    permission sait écrire (sous Windows avec sa lettre de lecteur, et partout des noms sans parenthèse, joker, \
    guillemet ni barre inverse) et pose GH_CONFIG_DIR à ce chemin, ou retire-le de GH_CONFIG_DIR (sans GH_CONFIG_DIR \
    ni XDG_CONFIG_HOME, gh le garde sous le dossier personnel) ; puis relance.";

/// La correction du refus 6023 d'un fichier où cargo garde ses jetons (`credentials.toml`, ou l'ancien `credentials`).
const JETON_DE_CARGO_A_DEPLACER: &str = "Range le dossier de cargo à un chemin absolu qu'un mur sait fermer (sous \
    Windows avec sa lettre de lecteur, et partout des noms sans joker : * ? [ ] { }) et pose CARGO_HOME à ce chemin, \
    ou efface ce fichier si ses jetons ne servent plus, car `cargo logout` le laisse en place ; puis relance.";

/// Les jokers qu'un chemin de `lecture` ne porte pas, et qu'un fichier de jeton ne porte pas non plus : le mur les
/// lirait comme un motif, et ne fermerait pas ce fichier.
const JOKERS: [char; 6] = ['*', '?', '[', ']', '{', '}'];

/// Le fichier du dossier de configuration de gh où l'humain garde son jeton, faute de trousseau.
const JETON_DE_GH: &str = "hosts.yml";

/// La correction du refus 6023 du `.claude` du dossier personnel.
const PERSONNEL_A_QUITTER: &str = "Pose CLAUDE_CONFIG_DIR à un chemin absolu qu'une règle de permission sait écrire \
    (sous Windows avec sa lettre de lecteur, et partout des noms sans parenthèse, joker, guillemet ni barre inverse), \
    connecte claude dans ce dossier, puis retire l'ancien fichier de connexion, .credentials.json, du .claude du \
    dossier personnel ; puis relance.";

/// La correction du même refus quand `CLAUDE_CONFIG_DIR` est posé : la connexion de claude vit là, et le fichier de
/// connexion du dossier personnel, qu'aucune règle ne sait fermer, n'a plus de raison d'y rester.
const PERSONNEL_A_RETIRER: &str = "Retire du .claude du dossier personnel son fichier de connexion, .credentials.json, \
    ou déplace-le : la connexion de claude vit dans CLAUDE_CONFIG_DIR ; puis relance.";

/// La correction du refus 6023 du git commun du dépôt visé.
const COMMUN_A_DEPLACER: &str = "Pose le dépôt visé, et son git commun, à un chemin absolu qu'une règle de \
    permission sait écrire : sous Windows avec sa lettre de lecteur, et partout des noms sans parenthèse, joker, \
    guillemet ni barre inverse ; puis relance.";

#[derive(Clone)]
pub(crate) struct Profil {
    sorte: Sorte,
    delai_main: Duration,
    delai_preuve: Duration,
    /// Le plafond de dépense de chaque main, en centimes de dollar (`plafond`).
    plafond: u64,
    /// Les chemins que nulle main ne change : [`LECONS`] d'abord, toujours, puis ceux de `proteges`, de la forme des
    /// `fichiers` d'une tâche.
    proteges: Vec<String>,
    /// Les réglages de la clé `mesure`, aucun par défaut.
    mesure: Mesure,
}

/// Le dossier des leçons du dépôt visé, à sa racine : protégé de toute main, que le profil le nomme ou non.
pub(crate) const LECONS: &str = ".agents/skills/";

/// Ce que nulle main ne change, à toute profondeur du dépôt et sous tout profil : un nom de fichier, ou un dossier fini
/// par `/`. Un agent charge de lui-même ces fichiers comme consignes, réglages ou savoir-faire (les docs de Claude
/// Code, Codex, Hermes, Vibe, Gemini et Antigravity, lues le 31/12/2026 et le 01/01/2027) ; `lydite.project` est la
/// fiche du projet. Écrits par une main, ils commanderaient les agents suivants, et une vague sans tâche critique n'a
/// pas de relecteur. La liste est fermée, et aucune clé ne la lève : un tel fichier se change hors d'une main, dans une
/// PR qu'une personne lit. Le README la dit telle quelle. `.claude/` n'y est pas : 7006 le refuse déjà.
// raccourci : le nom fait la protection ; ce qu'un de ces fichiers importe, ou vise par un lien, reste libre si
// `proteges` ne le nomme pas. Monter (lire les liens du départ) si un dépôt range ses consignes ainsi
pub(crate) const PROTEGES_D_OFFICE: [&str; 16] = [
    "AGENTS.md",
    "AGENTS.override.md",
    "CLAUDE.md",
    "CLAUDE.local.md",
    "GEMINI.md",
    ".hermes.md",
    "HERMES.md",
    ".cursorrules",
    "lydite.project",
    ".agents/hooks.json",
    LECONS,
    ".codex/",
    ".cursor/rules/",
    ".gemini/",
    ".hermes/",
    ".vibe/",
];

/// `chemin`, tel que git le rend, est protégé d'office : une entrée de [`PROTEGES_D_OFFICE`] y tient, à toute
/// profondeur, comparée nom par nom, sans la casse ([`sans_casse`]) ni les points et les blancs de fin que Windows ôte.
/// Un fichier, un lien ou un dépôt imbriqué (que git dit avec une barre finale) à la place d'un dossier qui mène à une
/// entrée (`.agents`) en est un changement de même.
pub(crate) fn protege_d_office(chemin: &str) -> bool {
    let lu = |nom: &str| sans_casse(Path::new(nom.trim_end_matches(['.', ' '])));
    let noms: Vec<PathBuf> = chemin.split_terminator('/').map(lu).collect();
    // `zip` s'arrête au plus court : un chemin qui finit avant l'entrée est l'un de ses dossiers.
    let tient = |debut: usize, entree: &str| entree.split_terminator('/').zip(&noms[debut..]).all(|(a, b)| lu(a) == *b);
    (0..noms.len()).any(|debut| PROTEGES_D_OFFICE.iter().any(|entree| tient(debut, entree)))
}

#[derive(Clone)]
enum Sorte {
    /// Une main brute : sa commande telle quelle, rien de prêté ni de déclaré (`faux`). La main d'un profil qui n'est
    /// pas Claude Code n'est pas celle-ci : c'est une [`Claude`] de la sorte `commande`, que son `conducteur` dit.
    // raccourci : seul `Profil::faux`, des tests, la construit ; une main brute lancée pour de bon la construirait, et
    // rustc dira alors cette attente inutile
    #[cfg_attr(not(test), expect(dead_code))]
    Brute(Vec<String>),
    /// Une main que son profil déclare : Claude Code, ou, si `conducteur` est posé, une main de la sorte `commande`.
    Claude(Box<Claude>),
}

#[derive(Clone)]
struct Claude {
    nom: String,
    /// Le fichier du profil, `None` pour le profil intégré.
    fichier: Option<PathBuf>,
    /// Le fichier de l'empreinte acceptée du profil intégré, `<dossier de Kraken>/profils/<nom>.empreinte` : posé par
    /// [`Profil::avec_garde`], jamais par `lire`. `None` pour un profil en fichier, qui garde la sienne à côté de lui.
    garde_integree: Option<PathBuf>,
    /// Le SHA-256 du fichier, ou du texte intégré, en 64 hexadécimaux minuscules.
    empreinte: String,
    programme: String,
    /// Le script que `programme` fait tourner (`conducteur`) : `Some`, la main est de la sorte `commande`, et non
    /// Claude Code. Ce champ dit la sorte à lui seul ([`Profil::commande`]).
    conducteur: Option<String>,
    /// Le SHA-256 du conducteur que l'humain a accepté, lu et comparé par [`Profil::garder_le_conducteur`] : sans lui,
    /// aucune main de la sorte `commande` ne part.
    conducteur_accepte: Option<String>,
    modele: String,
    relance: String,
    /// Le modèle du découpeur, pour ses deux tentatives.
    decoupeur: String,
    /// Le modèle du relecteur, pour ses deux tentatives.
    relecteur: String,
    /// L'effort de la main à sa première tentative (`effort`), `None` sans clé : Claude Code prend son défaut.
    effort: Option<String>,
    /// L'effort de la main à sa relance (`effort_relance`), de même.
    effort_relance: Option<String>,
    /// L'effort du découpeur, pour ses deux tentatives (`effort_decoupeur`), de même.
    effort_decoupeur: Option<String>,
    /// L'effort du relecteur, pour ses deux tentatives (`effort_relecteur`), de même.
    effort_relecteur: Option<String>,
    /// Les efforts qu'une tâche de plan peut demander (`efforts_permis`), `None` sans clé : tout effort est permis.
    efforts_permis: Option<Vec<String>>,
    /// Le fournisseur que le profil nomme, `None` pour une main qui parle chez Anthropic.
    fournisseur: Option<FournisseurDuProfil>,
    /// `api_relecteur = anthropic` : le relecteur parle chez Anthropic, et non chez le fournisseur.
    relecteur_chez_anthropic: bool,
    /// Le nom de la variable que `cle` nomme, pour une main qui ne parle pas au fournisseur du profil (le relecteur
    /// sous `api_relecteur`) : sa main ne la reçoit pas. `None` sinon.
    cle_retiree: Option<String>,
    /// Les prix déclarés (`prix`) : le modèle, puis ses [`Prix`]. Vide sans `api`.
    prix: Vec<(String, Prix)>,
    /// Le mur du profil (`mur`) : demandé, exigé et rejoué par srt, ou exigé et rejoué par le mur natif.
    mur: Mur,
    /// Les sortants et les `mcp__<serveur>` déclarés, dans l'ordre du fichier.
    outils: Vec<String>,
    mcp: Option<String>,
    reseau: Vec<String>,
    lecture: Vec<String>,
    /// Le numéro de la ligne `lecture`, que nomme un refus de `borner`.
    ligne_lecture: usize,
    /// Ce que `borner` a posé ; sans lui, la main ne part pas.
    bornes: Option<Bornes>,
    /// Le programme qui rejoue la preuve sous un mur exigé : `srt`, ou ce que pose [`Profil::avec_srt`].
    srt: OsString,
    /// Le fichier réel de l'exécutable de Lydite (au bout des liens), que `preparer` résout : sous un mur exigé, les
    /// commandes le lisent, lui seul, et la preuve prêtée qui appelle `lydite` par son nom se lance. `None` s'il ne
    /// s'est pas résolu : rien n'est prêté de plus.
    lydite: Option<PathBuf>,
}

/// Le mur qui rejoue la preuve d'un profil ([`Profil::mur_du_rejeu`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MurDuRejeu {
    /// Un mur demandé, ou une main brute : la preuve se rejoue hors du mur.
    Aucun,
    /// Un mur exigé par `mur = exige` : srt rejoue la preuve.
    Srt,
    /// Un mur exigé par `mur = natif` : le mur natif de Lydite (bubblewrap et `lydite-reseau`) rejoue la preuve.
    Natif,
}

/// Le fournisseur tel que la main le reçoit ([`Profil::fournisseur`]) : trois champs nommés, que rien ne permet
/// d'échanger sans le voir. Son `Debug` ne montre jamais la clé.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Fournisseur<'a> {
    /// L'URL de l'API (`ANTHROPIC_BASE_URL`).
    pub(crate) api: &'a str,
    /// La clé (`ANTHROPIC_API_KEY`), qui ne va qu'à la main.
    pub(crate) cle: &'a str,
    /// Le nom de la variable d'environnement de Kraken qui tient la clé.
    pub(crate) variable: &'a str,
}

impl std::fmt::Debug for Fournisseur<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let masque = "…";
        f.debug_struct("Fournisseur")
            .field("api", &self.api)
            .field("cle", &masque)
            .field("variable", &self.variable)
            .finish()
    }
}

/// Ce que l'environnement d'une main Claude reçoit et perd du fournisseur de son profil ([`Profil::environnement`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Environnement<'a> {
    /// La main parle au fournisseur : l'URL de son API et sa clé lui sont posées, la variable qui la tient et un
    /// `ANTHROPIC_AUTH_TOKEN` hérité lui sont retirés.
    Fournisseur(Fournisseur<'a>),
    /// La main parle chez Anthropic, sous la connexion de l'humain, sous un profil qui nomme un fournisseur (le
    /// relecteur sous `api_relecteur`) : seule la variable que `cle` nomme lui est retirée. Une main de la sorte
    /// `commande` n'a ni l'URL ni la clé de Claude Code à recevoir : elle n'a que cette variable à perdre, que sa clé
    /// soit lue ou non.
    SansLaCle(&'a str),
}

/// Le fournisseur d'une main Claude, quand son profil en nomme un : une API au format d'Anthropic, et la variable
/// d'environnement de Kraken qui tient sa clé. Sans la valeur de la variable, que [`Profil::fournir`] lit au
/// lancement, la main ne part pas : elle parlerait à l'URL du fournisseur avec les identifiants de l'humain. Aucun
/// `Debug` : la valeur ne s'écrit nulle part.
#[derive(Clone)]
struct FournisseurDuProfil {
    /// L'URL de l'API, telle que le profil l'écrit (`ANTHROPIC_BASE_URL` de la main).
    api: String,
    /// Son hôte, port compris, que le fil note : un jeton, de l'ASCII sans blanc.
    hote: String,
    /// Le nom de la variable d'environnement qui tient la clé.
    cle: String,
    /// La clé, lue dans cette variable ; `None` tant que `fournir` ne l'a pas lue. Elle ne va qu'à la main
    /// (`ANTHROPIC_API_KEY`).
    valeur: Option<String>,
}

/// Ce que `borner` pose sur une main Claude : le dossier de Kraken, tel quel et en règle de permission, les dossiers de
/// connexion de Claude en règle, le dossier que nomme `CLAUDE_CONFIG_DIR` tel quel, le dossier de configuration de gh
/// tel quel et en règle, le git commun du dépôt visé, tel quel et en règle, et les fichiers où cargo garde ses jetons.
#[derive(Clone)]
struct Bornes {
    dossier: String,
    regle: String,
    /// Les dossiers de connexion de Claude en règle, sans doublon, dans l'ordre où `borner` les prend.
    connexions: Vec<String>,
    /// Le dossier que nomme `CLAUDE_CONFIG_DIR`, tel quel, `None` s'il n'est pas posé : il se ferme aux commandes,
    /// comme celui de gh. Le `.claude` du dossier personnel n'y est pas : `~/` le ferme déjà.
    config: Option<String>,
    /// Le dossier de configuration de gh, tel quel puis en règle, `None` s'il n'est pas nommé.
    gh: Option<(String, String)>,
    git_commun: String,
    commun: String,
    /// Les fichiers où cargo garde ses jetons, tels quels : vide après `borner_selon`, rempli par
    /// [`Profil::fermer_les_jetons`]. Ils se ferment aux commandes (`denyRead`) après le dossier de gh.
    jetons: Vec<String>,
}

/// Ce que [`Profil::demande`] rend pour une tentative : la ligne de commande de la main, et ce qu'elle déclare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Demande {
    /// Le programme, puis ses arguments.
    pub(crate) argv: Vec<String>,
    /// `None` pour une main brute, qui ne déclare rien.
    pub(crate) declaration: Option<Declaration>,
}

/// Ce qu'une main Claude déclare de son lancement, dont le `main.lancement` du fil est fait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Declaration {
    /// Le nom du profil.
    pub(crate) profil: String,
    /// Son empreinte, en 64 hexadécimaux minuscules.
    pub(crate) empreinte: String,
    /// La main est de la sorte `commande`, et non Claude Code.
    pub(crate) commande: bool,
    /// Le modèle de la tentative : `modele` à la première, `relance` ensuite.
    pub(crate) modele: String,
    /// L'effort de la tentative, `None` sans clé : `effort` à la première tentative, `effort_relance` ensuite (ou
    /// celui du rôle du découpeur et du relecteur).
    pub(crate) effort: Option<String>,
    /// Ce que le profil demande du mur : l'exiger (srt rejoue la preuve), le demander seulement, ou l'exiger et
    /// rejouer la preuve dans le mur natif.
    pub(crate) mur: Mur,
    /// Le JSON exact de `--settings` ; sous la sorte `commande`, les règles de son mur et l'empreinte de son
    /// conducteur.
    pub(crate) reglages: String,
    /// Les noms des serveurs du `mcpServers` de `--mcp-config`, triés : ceux que le constat attend à l'ouverture.
    /// `None` si `--mcp-config` ne part pas.
    pub(crate) mcp: Option<Vec<String>>,
    /// L'hôte de l'`api` du profil, le fournisseur déclaré de la main ; `None` si le profil n'en nomme aucun.
    pub(crate) fournisseur: Option<String>,
}

impl Declaration {
    /// Le `main.lancement` de la tentative `tentative` de la main `main` de la vague `vague` : ce que le profil
    /// déclare, et `reglages_depot`, les réglages du dépôt que le bac porte à cet instant, lus juste avant (voir
    /// `bac::reglages_du_bac`).
    pub(crate) fn lancement_selon(
        &self,
        vague: &str,
        main: usize,
        tentative: usize,
        reglages_depot: String,
    ) -> Evenement {
        Evenement::Lancement {
            vague: vague.into(),
            main,
            tentative,
            profil: self.profil.clone(),
            empreinte: self.empreinte.clone(),
            commande: self.commande,
            modele: self.modele.clone(),
            effort: self.effort.clone(),
            mur: self.mur,
            reglages: self.reglages.clone(),
            reglages_depot,
        }
    }

    /// Le `main.fournisseur` de la même tentative, que le fil note juste après son lancement : l'hôte de l'`api` du
    /// profil, toujours déclaré. `None` si le profil ne nomme aucun fournisseur.
    pub(crate) fn fournisseur(&self, vague: &str, main: usize, tentative: usize) -> Option<Evenement> {
        let fournisseur = self.fournisseur.clone()?;
        Some(Evenement::Fournisseur { vague: vague.into(), main, tentative, fournisseur })
    }
}

impl Profil {
    /// Le temps que la vérification a pour finir : au-delà, elle est un échec.
    pub(crate) fn delai_preuve(&self) -> Duration {
        self.delai_preuve
    }

    pub(crate) fn delai_main(&self) -> Duration {
        self.delai_main
    }

    /// Le plafond de dépense de chaque main, en dollars, tel que la ligne de commande le porte : `20`, `7.5`, `0.25`.
    pub(crate) fn plafond(&self) -> String {
        let (dollars, centimes) = (self.plafond / 100, self.plafond % 100);
        match centimes {
            0 => dollars.to_string(),
            c if c % 10 == 0 => format!("{dollars}.{}", c / 10),
            c => format!("{dollars}.{c:02}"),
        }
    }

    /// Ce que compte une main de ce profil qui est partie sans rendre de compte lisible, ou qui se contredit, en
    /// micro-dollars : son plafond entier, car rien ne dit ce qui manque.
    pub(crate) fn plancher(&self) -> u64 {
        self.plafond.saturating_mul(10_000)
    }

    /// Ce que `lydite profil` dit de ce profil, une rangée par ligne, dans l'ordre : le nom et sa source, l'empreinte,
    /// le modèle et la relance, le relecteur chez Anthropic sous `api_relecteur` seulement, l'effort de chaque rôle, le
    /// mur, la preuve, le plafond par main, les deux délais. Tout vient du profil lu, et rien d'autre n'est lu. Une
    /// main brute n'a pas de fichier : une seule rangée. Un profil de la sorte `commande` garde le nom, l'empreinte,
    /// la preuve, le plafond et les délais, et dit à leur place de ceux de Claude Code, après l'empreinte, cinq
    /// rangées : sa sorte, son programme et son conducteur, son fournisseur et le nom de sa clé, ses trois modèles,
    /// son mur exigé ; ni effort ni bac à sable de Claude Code.
    pub(crate) fn rangees(&self) -> Vec<String> {
        let Sorte::Claude(claude) = &self.sorte else { return vec!["raw hand: no profile to read".into()] };
        let source = claude.fichier.as_ref().map_or_else(|| "built-in".to_string(), |f| f.display().to_string());
        let (mur, preuve) = match claude.mur {
            Mur::Exige => {
                ("required: the hand's commands run in Claude Code's sandbox", "replayed by srt, inside the wall")
            }
            Mur::Natif => (
                "required: the hand's commands run in Claude Code's sandbox",
                "replayed by Lydite's native wall (bubblewrap), inside the wall",
            ),
            Mur::Demande => (
                "requested: the hand's commands may run outside the sandbox, and see the provider's key if there is \
                 one",
                "replayed outside the wall",
            ),
        };
        let chez_anthropic = claude.fournisseur.as_ref().filter(|_| claude.relecteur_chez_anthropic);
        let relecteur = chez_anthropic.map(|fournisseur| {
            format!("reviewer: {}, at Anthropic (the hands at {})", claude.relecteur, fournisseur.hote)
        });
        let nom = [format!("profile: {} ({source})", claude.nom), format!("fingerprint: {}", claude.empreinte)];
        let fin = [
            format!("proof: {preuve}"),
            format!("ceiling per hand: ${}", self.plafond()),
            format!("hand timeout: {} s", self.delai_main.as_secs()),
            format!("proof timeout: {} s", self.delai_preuve.as_secs()),
        ];
        if let (Some(conducteur), Some(fournisseur)) = (&claude.conducteur, &claude.fournisseur) {
            let sorte = [
                "kind: `commande`, not Claude Code: no hand of this kind starts in this version".to_string(),
                format!("program: {}; conductor: {conducteur}", claude.programme),
                format!("provider: {}, its key in {}", fournisseur.hote, fournisseur.cle),
                format!("model: {}; retry: {}; reviewer: {}", claude.modele, claude.relance, claude.relecteur),
                "wall: required".to_string(),
            ];
            return nom.into_iter().chain(sorte).chain(fin).collect();
        }
        let modeles = format!("model: {}; retry: {}", claude.modele, claude.relance);
        let reste = [
            format!(
                "effort: {}; retry: {}; splitter: {}; reviewer: {}",
                effort_dit(&claude.effort),
                effort_dit(&claude.effort_relance),
                effort_dit(&claude.effort_decoupeur),
                effort_dit(&claude.effort_relecteur),
            ),
            format!("allowed efforts: {}", claude.efforts_permis.as_ref().map_or("any".into(), |e| e.join(", "))),
            format!("wall: {mur}"),
        ];
        nom.into_iter().chain([modeles]).chain(relecteur).chain(reste).chain(fin).collect()
    }

    /// Les réglages de mesure du profil (clé `mesure`) ; aucun pour une main brute.
    pub(crate) fn mesure(&self) -> Mesure {
        self.mesure
    }

    /// Un profil de test aux réglages de mesure qu'on lui donne, comme le ferait la clé `mesure`.
    #[cfg(test)]
    pub(crate) fn avec_mesure(mut self, mesure: Mesure) -> Profil {
        self.mesure = mesure;
        self
    }

    /// Une copie de ce profil aux modèles d'une tâche : `modele` pour sa première tentative, `relance` pour la
    /// seconde, chacun à défaut celui du profil. Tout le reste est celui du profil (empreinte, bornes, mur, délais) :
    /// la copie se lance, se déclare et se constate comme lui, sous le modèle de la tâche, et le profil lui-même ne
    /// bouge pas. Une main brute n'a pas de modèle : sa copie est la même.
    pub(crate) fn avec_modeles(&self, modele: Option<&str>, relance: Option<&str>) -> Profil {
        let mut copie = self.clone();
        if let Sorte::Claude(claude) = &mut copie.sorte {
            if let Some(modele) = modele {
                claude.modele = modele.into();
            }
            if let Some(relance) = relance {
                claude.relance = relance.into();
            }
        }
        copie
    }

    /// Une copie de ce profil aux efforts d'un rôle : `effort` pour la première tentative de sa main, `effort_relance`
    /// pour la seconde, chacun `None` pour le défaut de Claude Code. Tout le reste est celui du profil ; le profil
    /// lui-même ne bouge pas. Une main brute n'a pas d'effort : sa copie est la même.
    pub(crate) fn avec_efforts(&self, effort: Option<&str>, relance: Option<&str>) -> Profil {
        let mut copie = self.clone();
        if let Sorte::Claude(claude) = &mut copie.sorte {
            claude.effort = effort.map(String::from);
            claude.effort_relance = relance.map(String::from);
        }
        copie
    }

    /// Le profil permet cet effort à une tâche de plan (`efforts_permis`) : sans la clé, et pour une main brute, tout
    /// effort est permis. Sous la sorte `commande`, aucun : un effort est un réglage de Claude Code, qu'une main de
    /// cette sorte ignorerait en silence, et `efforts_permis` n'est pas une clé de cette sorte.
    pub(crate) fn permet_l_effort(&self, effort: &str) -> bool {
        match &self.sorte {
            Sorte::Claude(_) if self.commande().is_some() => false,
            Sorte::Claude(claude) => {
                claude.efforts_permis.as_ref().is_none_or(|permis| permis.iter().any(|e| e == effort))
            }
            Sorte::Brute(_) => true,
        }
    }

    /// Le profil du découpeur : celui-ci, à l'effort `effort_decoupeur` pour ses deux tentatives.
    pub(crate) fn pour_le_decoupeur(&self) -> Profil {
        let effort = self.effort_decoupeur();
        self.avec_efforts(effort, effort)
    }

    /// Le profil du relecteur : celui-ci, à l'effort `effort_relecteur` pour ses deux tentatives. Sous
    /// `api_relecteur = anthropic`, il ne nomme plus de fournisseur ni de prix : sa main parle chez Anthropic, sous la
    /// connexion de l'humain, et la variable que `cle` nomme lui reste retirée ([`Profil::environnement`]).
    pub(crate) fn pour_le_relecteur(&self) -> Profil {
        let effort = self.effort_relecteur();
        let mut copie = self.avec_efforts(effort, effort);
        if let Sorte::Claude(claude) = &mut copie.sorte
            && claude.relecteur_chez_anthropic
            && let Some(fournisseur) = claude.fournisseur.take()
        {
            claude.cle_retiree = Some(fournisseur.cle);
            claude.prix.clear();
        }
        copie
    }

    /// Le profil de la main de correction de la relecture : celui-ci, à l'effort `effort_relance` pour ses deux
    /// tentatives, comme son modèle est `relance`.
    pub(crate) fn pour_la_correction(&self) -> Profil {
        let effort = self.effort_relance();
        self.avec_efforts(effort, effort)
    }

    /// L'effort du découpeur (`effort_decoupeur`) ; `None` sans clé, et pour une main brute.
    pub(crate) fn effort_decoupeur(&self) -> Option<&str> {
        match &self.sorte {
            Sorte::Claude(claude) => claude.effort_decoupeur.as_deref(),
            Sorte::Brute(_) => None,
        }
    }

    /// L'effort du relecteur (`effort_relecteur`) ; `None` sans clé, et pour une main brute.
    pub(crate) fn effort_relecteur(&self) -> Option<&str> {
        match &self.sorte {
            Sorte::Claude(claude) => claude.effort_relecteur.as_deref(),
            Sorte::Brute(_) => None,
        }
    }

    /// L'effort de la relance (`effort_relance`) : celui de la seconde tentative d'une main, et de la main qui corrige
    /// les remarques d'une relecture ; `None` sans clé, et pour une main brute.
    pub(crate) fn effort_relance(&self) -> Option<&str> {
        match &self.sorte {
            Sorte::Claude(claude) => claude.effort_relance.as_deref(),
            Sorte::Brute(_) => None,
        }
    }

    /// Le modèle du découpeur, la clé `decoupeur` (`opus` par défaut), pour ses deux tentatives ; `None` pour une main
    /// brute, qui n'a pas de modèle.
    pub(crate) fn decoupeur(&self) -> Option<&str> {
        match &self.sorte {
            Sorte::Claude(claude) => Some(&claude.decoupeur),
            Sorte::Brute(_) => None,
        }
    }

    /// Le modèle du relecteur, la clé `relecteur` (`opus` par défaut), pour ses deux tentatives ; `None` pour une main
    /// brute, qui n'a pas de modèle.
    pub(crate) fn relecteur(&self) -> Option<&str> {
        match &self.sorte {
            Sorte::Claude(claude) => Some(&claude.relecteur),
            Sorte::Brute(_) => None,
        }
    }

    /// Le modèle de la relance, la clé `relance` (`sonnet` par défaut) : celui de la seconde tentative d'une main,
    /// et de la main qui corrige les remarques bloquantes d'une relecture, à ses deux tentatives. `None` pour une main
    /// brute, qui n'a pas de modèle.
    pub(crate) fn relance(&self) -> Option<&str> {
        match &self.sorte {
            Sorte::Claude(claude) => Some(&claude.relance),
            Sorte::Brute(_) => None,
        }
    }

    /// Le modèle de la première tentative, la clé `modele` (`sonnet` par défaut) ; `None` pour une main brute.
    pub(crate) fn modele(&self) -> Option<&str> {
        match &self.sorte {
            Sorte::Claude(claude) => Some(&claude.modele),
            Sorte::Brute(_) => None,
        }
    }

    /// L'effort de la première tentative (`effort`) ; `None` sans clé, et pour une main brute.
    pub(crate) fn effort(&self) -> Option<&str> {
        match &self.sorte {
            Sorte::Claude(claude) => claude.effort.as_deref(),
            Sorte::Brute(_) => None,
        }
    }

    /// Ce que la main reçoit de son fournisseur : l'URL de l'API (`ANTHROPIC_BASE_URL`), la clé
    /// (`ANTHROPIC_API_KEY`) et le nom de la variable qui la tient. `None` sans fournisseur, une main brute comprise,
    /// et tant que [`Profil::fournir`] n'a pas lu la clé : la main d'un tel profil ne part pas alors (voir
    /// [`Profil::demande`]).
    pub(crate) fn fournisseur(&self) -> Option<Fournisseur<'_>> {
        let Sorte::Claude(claude) = &self.sorte else { return None };
        let fournisseur = claude.fournisseur.as_ref()?;
        Some(Fournisseur {
            api: fournisseur.api.as_str(),
            cle: fournisseur.valeur.as_deref()?,
            variable: fournisseur.cle.as_str(),
        })
    }

    /// Le nom de ce profil s'il est de la sorte `commande`, une main qui n'est pas Claude Code ; `None` pour tout
    /// autre, une main brute comprise. Le reste du code reconnaît cette sorte par là.
    pub(crate) fn commande(&self) -> Option<&str> {
        match &self.sorte {
            Sorte::Claude(claude) if claude.conducteur.is_some() => Some(claude.nom.as_str()),
            Sorte::Claude(_) | Sorte::Brute(_) => None,
        }
    }

    /// Ce que l'environnement de la main reçoit et perd du fournisseur du profil : son URL, sa clé et la variable qui
    /// la tient, à retirer, si elle lui parle ([`Profil::fournisseur`]) ; la seule variable à retirer si elle parle
    /// chez Anthropic sous un profil qui nomme un fournisseur (le relecteur sous `api_relecteur`) ; `None` sinon. Une
    /// main de la sorte `commande` ne reçoit ni `ANTHROPIC_BASE_URL` ni `ANTHROPIC_API_KEY` : elle perd seulement la
    /// variable que `cle` nomme, que sa clé soit lue ou non.
    pub(crate) fn environnement(&self) -> Option<Environnement<'_>> {
        if self.commande().is_some() {
            return self.variable_de_la_cle().map(Environnement::SansLaCle);
        }
        if let Some(fournisseur) = self.fournisseur() {
            return Some(Environnement::Fournisseur(fournisseur));
        }
        let Sorte::Claude(claude) = &self.sorte else { return None };
        claude.cle_retiree.as_deref().map(Environnement::SansLaCle)
    }

    /// La main parle au fournisseur que le profil nomme (`api`), et non chez Anthropic : faux sans fournisseur, une
    /// main brute comprise, et pour le relecteur sous `api_relecteur`.
    pub(crate) fn parle_a_un_fournisseur(&self) -> bool {
        matches!(&self.sorte, Sorte::Claude(claude) if claude.fournisseur.is_some())
    }

    /// Le nom de la variable d'environnement qui tient la clé du fournisseur, `None` si le profil n'en nomme aucun : la
    /// preuve que Kraken rejoue ne la reçoit pas, car la clé ne va qu'aux mains qui lui parlent. Le profil du
    /// relecteur sous `api_relecteur` la nomme encore.
    pub(crate) fn variable_de_la_cle(&self) -> Option<&str> {
        let Sorte::Claude(claude) = &self.sorte else { return None };
        claude.fournisseur.as_ref().map(|fournisseur| fournisseur.cle.as_str()).or(claude.cle_retiree.as_deref())
    }

    /// Les chemins qu'aucune main ne change : [`LECONS`], toujours (sans la clé `proteges`, et pour une main brute
    /// aussi), puis les `proteges` du profil. [`PROTEGES_D_OFFICE`] s'y ajoute sans y être : [`protege_d_office`].
    pub(crate) fn proteges(&self) -> &[String] {
        &self.proteges
    }

    /// Un profil de test aux chemins protégés qu'on lui donne, comme le ferait la clé `proteges` : les leçons
    /// restent protégées.
    #[cfg(test)]
    pub(crate) fn avec_proteges(mut self, proteges: &[&str]) -> Profil {
        self.proteges = [LECONS].iter().chain(proteges).map(|chemin| chemin.to_string()).collect();
        self
    }

    /// Les [`Prix`] d'un modèle chez le fournisseur du profil, en micro-dollars par million de jetons ; `None` si le
    /// profil ne lui donne pas de prix. Un prix du cache que le profil ne donne pas vaut le prix d'entrée.
    pub(crate) fn prix(&self, modele: &str) -> Option<Prix> {
        let Sorte::Claude(claude) = &self.sorte else { return None };
        claude.prix.iter().find(|(nom, _)| nom == modele).map(|(_, prix)| *prix)
    }

    /// Un profil de test : la commande et le délai qu'on lui donne.
    #[cfg(test)]
    pub(crate) fn faux(main: Vec<String>, delai_preuve: Duration) -> Profil {
        Profil {
            sorte: Sorte::Brute(main),
            delai_main: DELAI_MAIN,
            delai_preuve,
            plafond: PLAFOND_MAIN,
            proteges: vec![LECONS.to_string()],
            mesure: Mesure::default(),
        }
    }

    /// Pose le chemin de l'empreinte acceptée d'un profil intégré : `charger_dans` le tient du dossier de Kraken, où
    /// `lydite accept` l'écrit. Sans effet sur un profil en fichier ni sur une main brute, qui gardent la leur.
    pub(crate) fn avec_garde(mut self, garde: PathBuf) -> Profil {
        if let Sorte::Claude(claude) = &mut self.sorte
            && claude.fichier.is_none()
        {
            claude.garde_integree = Some(garde);
        }
        self
    }

    /// Le profil a l'empreinte que l'humain a acceptée : celle de `<nom>.empreinte`, à côté de son fichier, que `lire`
    /// lit (`None` s'il est absent), comme `preparer_dans` la lit dans le dossier de Kraken. Le profil intégré se garde
    /// de même, dans le fichier que [`Profil::avec_garde`] lui a posé ; sans ce chemin, il est refusé en 6011, jamais
    /// passé en silence. Absente, c'est le refus 6011 ; autre, le refus 6012, qui dit l'acceptée et la lue ; illisible,
    /// le refus 6006, que `lire` rend. Une main brute n'a rien à garder : `lire` n'est pas appelée.
    pub(crate) fn garder_selon(&self, lire: impl Fn(&Path) -> Result<Option<String>, Refus>) -> Result<(), Refus> {
        let Sorte::Claude(claude) = &self.sorte else { return Ok(()) };
        let Some(fichier) = &claude.fichier else { return self.garder_l_integre(claude, lire) };
        let (garde, nom, lue) = (fichier.with_extension("empreinte"), &claude.nom, &claude.empreinte);
        let Some(acceptee) = lire(&garde)? else {
            return Err(Refus::new(
                Code::ProfilNonAccepte,
                format!("{} n'a pas d'empreinte acceptée : {} est absent", fichier.display(), garde.display()),
                format!("Relis {}, puis accepte-le : lydite accepter {nom}.", fichier.display()),
            ));
        };
        if acceptee != *lue {
            return Err(Refus::new(
                Code::ProfilChange,
                format!("{} a changé : empreinte acceptée « {acceptee} », empreinte lue « {lue} »", fichier.display()),
                format!("Relis {}, puis réaccepte-le : lydite accepter {nom}.", fichier.display()),
            ));
        }
        Ok(())
    }

    /// [`Profil::garder_selon`] du profil intégré : son empreinte est celle de son texte, dans ce binaire ; l'accord
    /// est celui que `lydite accept` a écrit à `garde_integree`. Sans ce chemin, le refus 6011.
    fn garder_l_integre(
        &self,
        claude: &Claude,
        lire: impl Fn(&Path) -> Result<Option<String>, Refus>,
    ) -> Result<(), Refus> {
        let (nom, lue) = (&claude.nom, &claude.empreinte);
        let correction = format!(
            "Run `lydite accept {nom}`: it accepts the built-in profile at once, then prints it. Accept it again when \
             a new Lydite version changes it."
        );
        let Some(garde) = &claude.garde_integree else {
            let preuve = format!("the built-in profile \"{nom}\" has no known path for its accepted fingerprint");
            return Err(Refus::new(Code::ProfilNonAccepte, preuve, correction));
        };
        let Some(acceptee) = lire(garde)? else {
            let preuve =
                format!("the built-in profile \"{nom}\" has no accepted fingerprint: {} is absent", garde.display());
            return Err(Refus::new(Code::ProfilNonAccepte, preuve, correction));
        };
        if acceptee != *lue {
            let preuve = format!(
                "the built-in profile \"{nom}\" has changed: accepted fingerprint « {acceptee} » ({}), built-in \
                 fingerprint « {lue} »",
                garde.display()
            );
            return Err(Refus::new(Code::ProfilChange, preuve, correction));
        }
        Ok(())
    }

    /// Pose sur une main Claude ce que ses réglages tiennent du lancement : le dossier de Kraken et les dossiers de
    /// connexion de Claude, que ses règles ferment, et le git commun du dépôt visé, que ses commandes lisent et que
    /// ses règles ferment en écriture. Les dossiers de connexion sont `config`, la valeur de `CLAUDE_CONFIG_DIR` si
    /// elle est posée, puis le `.claude` de `personnel`, le dossier personnel, qui mène aussi les `~/` de `lecture` ;
    /// deux de même règle n'en font qu'un. Un chemin qu'une règle ne sait pas écrire, relatif compris, git commun
    /// compris, est le refus 6023, comme un chemin qui n'est pas de l'UTF-8 : sa correction dit quoi faire pour ce
    /// chemin-là. `CLAUDE_CONFIG_DIR` posé, la connexion de la main vit là : la paire du `.claude` du dossier
    /// personnel n'est plus exigée. Il se ferme encore si une règle l'écrit, mais sans fichier de connexion
    /// (`.credentials.json`, dont seule l'existence se regarde, jamais le contenu), un chemin qu'une règle ne sait
    /// pas écrire n'est ni fermé ni refusé ; avec lui, c'est le refus 6023, dont la correction dit de retirer ce
    /// fichier ou de le déplacer. Sans `CLAUDE_CONFIG_DIR`, rien ne change : ce `.claude` se ferme, ou est refusé.
    /// `CLAUDE_CONFIG_DIR` posé, son dossier, tel quel, se ferme aussi aux commandes de la main (`denyRead`) et du
    /// rejeu, après le dossier de Kraken et avant celui de gh, car ses règles `Read` et `Edit` ne valent pas pour les
    /// commandes ; sous le dossier personnel, il se ferme une seconde fois, sans rien changer. Le `.claude` du
    /// dossier personnel n'y entre pas : `~/` le ferme déjà.
    /// `gh`, le dossier de configuration de gh que `preparer` résout (`GH_CONFIG_DIR`, sinon `$XDG_CONFIG_HOME/gh`),
    /// où l'humain garde son jeton : il se traite comme un dossier de connexion. Il se ferme aux commandes de la main
    /// (`denyRead`) et du rejeu, son fichier de jeton, `hosts.yml`, à ses outils, ou c'est le refus 6023 ; sous le
    /// dossier personnel, déjà fermé, il se ferme une seconde fois, sans rien changer.
    /// Aux chemins qu'aucune `lecture` ne recouvre s'ajoute le dossier de gh par défaut, `.config/gh` de `personnel`,
    /// que `gh` soit donné ou non, sans rien ajouter à ce que le mur ferme : `~/` le ferme déjà. Une `lecture` qui
    /// recouvre l'un de ces dossiers, fermé ou non, ou mène par `~/` à un dossier personnel inconnu, est le refus 6009,
    /// dans quelque casse qu'elle l'écrive ([`sans_casse`]) ; le chemin qu'une entrée nomme se calcule par
    /// `chemin_de_lecture`, comme pour [`Profil::fermer_les_jetons`], qui ajoute les fichiers de jetons de cargo après
    /// ce que `borner_selon` pose : `jetons` reste vide ici. Une main brute n'a rien à borner. `presente` dit si un
    /// dossier de connexion garde son fichier de connexion, que `preparer_dans` regarde sur le disque ; elle n'est
    /// appelée que pour un chemin refusé, `CLAUDE_CONFIG_DIR` posé.
    // raccourci : les chemins de `lecture` se comparent tels qu'écrits, un lien vers le dossier de Kraken passe ;
    // monter (canoniser) si un profil doit s'en garder
    pub(crate) fn borner_selon(
        &mut self,
        dossier: &Path,
        git_commun: &Path,
        config: Option<&Path>,
        gh: Option<&Path>,
        personnel: Option<&Path>,
        presente: impl Fn(&Path) -> bool,
    ) -> Result<(), Refus> {
        let Sorte::Claude(claude) = &mut self.sorte else { return Ok(()) };
        let (kraken, de_config, de_personnel, de_gh) = (
            "le dossier de Lydite",
            "le dossier de connexion de Claude (CLAUDE_CONFIG_DIR)",
            "le dossier de connexion de Claude (dossier personnel)",
            "le dossier de configuration de gh",
        );
        let regle = en_regle(dossier, kraken, CHEMIN_A_REECRIRE)?;
        let commun = en_regle(git_commun, "le git commun du dépôt visé", COMMUN_A_DEPLACER)?;
        let corrige = if config.is_some() { PERSONNEL_A_RETIRER } else { PERSONNEL_A_QUITTER };
        let de_la_config = config.map(|config| (config.to_path_buf(), de_config, CONFIG_A_REECRIRE));
        let du_personnel = personnel.map(|personnel| (personnel.join(".claude"), de_personnel, corrige));
        let mut regles = Vec::new();
        if let Some((chemin, quoi, correction)) = &de_la_config {
            regles.push(en_regle(chemin, quoi, correction)?);
        }
        if let Some((chemin, quoi, correction)) = &du_personnel {
            match en_regle(chemin, quoi, correction) {
                Ok(regle) if !regles.contains(&regle) => regles.push(regle),
                Err(refus) if config.is_none() || presente(chemin) => return Err(refus),
                _ => {}
            }
        }
        let du_gh = match gh {
            Some(gh) => Some((gh.to_string_lossy().into_owned(), en_regle(gh, de_gh, GH_A_DEPLACER)?)),
            None => None,
        };
        let gh_par_defaut = personnel.filter(|personnel| personnel.is_absolute()).map(|p| p.join(".config").join("gh"));
        let mut gardes = vec![(dossier, kraken)];
        let connexions = de_la_config.iter().chain(&du_personnel);
        gardes.extend(connexions.map(|(chemin, quoi, _)| (chemin.as_path(), *quoi)));
        gardes.extend(gh.map(|gh| (gh, de_gh)));
        gardes.extend(gh_par_defaut.as_deref().map(|defaut| (defaut, de_gh)));
        let personnel = personnel.filter(|personnel| personnel.is_absolute());
        for entree in &claude.lecture {
            let faute = match chemin_de_lecture(entree, personnel) {
                Some(chemin) => {
                    let lue = sans_casse(&chemin);
                    let recouvre = |garde: &Path| {
                        let garde = sans_casse(garde);
                        garde.starts_with(&lue) || lue.starts_with(&garde)
                    };
                    let Some((garde, quoi)) = gardes.iter().find(|(garde, _)| recouvre(garde)) else { continue };
                    let tel_quel = garde.starts_with(&chemin) || chemin.starts_with(garde);
                    let casse = if tel_quel { "" } else { ", dans une autre casse" };
                    format!(
                        "une lecture ne recouvre pas {quoi} {} (ni lui, ni un de ses ancêtres, ni un chemin sous lui), \
                         et {entree} le recouvre{casse}",
                        garde.display()
                    )
                }
                None => format!("{entree} mène par ~/ au dossier personnel, qui n'est pas connu en chemin absolu"),
            };
            return Err(ligne_refusee(&claude.lieu(), &claude.nom, claude.ligne_lecture, Some("lecture"), &faute));
        }
        claude.bornes = Some(Bornes {
            dossier: dossier.to_string_lossy().into_owned(),
            regle,
            connexions: regles,
            config: config.map(|config| config.to_string_lossy().into_owned()),
            gh: du_gh,
            git_commun: git_commun.to_string_lossy().into_owned(),
            commun,
            jetons: Vec::new(),
        });
        Ok(())
    }

    /// Ferme aux commandes de la main et du rejeu les fichiers où cargo garde ses jetons, que `preparer` trouve sur le
    /// disque (`jetons`, absolus) : ils s'ajoutent à la fin des chemins fermés, après le dossier de gh, et la main, srt
    /// et le mur natif les reçoivent tous les trois. `personnel` est le dossier personnel, qui mène les `~/` de
    /// `lecture`. Un fichier dont le chemin n'est pas de l'UTF-8, ou porte un joker, ne se fermerait pas, en silence :
    /// c'est le refus 6023, qui le nomme. Une entrée de `lecture` qui nomme exactement l'un de ces fichiers, en absolu
    /// ou par `~/`, dans quelque casse que ce soit ([`sans_casse`]), l'emporterait sur la fermeture : c'est le refus
    /// 6009, qui nomme le fichier et l'entrée. Un dossier lu qui contient un de ces fichiers passe, car le fichier
    /// reste fermé dessous ; écrit dans une autre casse que lui, il est refusé de même, car le fichier se rouvrirait
    /// sous un chemin que rien ne ferme. Un profil non borné, ou une main brute, n'a rien à fermer. Ce qui était posé
    /// par un appel précédent est remplacé.
    pub(crate) fn fermer_les_jetons(&mut self, jetons: Vec<PathBuf>, personnel: Option<&Path>) -> Result<(), Refus> {
        let Sorte::Claude(claude) = &mut self.sorte else { return Ok(()) };
        if claude.bornes.is_none() {
            return Ok(());
        }
        let mut fermes = Vec::new();
        for jeton in &jetons {
            let texte = jeton.to_str().filter(|texte| !texte.contains(JOKERS));
            let Some(texte) = texte else {
                let preuve = format!(
                    "le fichier de jetons de cargo {} ne se ferme pas : son chemin n'est pas de l'UTF-8 ou porte un \
                     joker",
                    jeton.display()
                );
                return Err(Refus::new(Code::DossierCheminRefuse, preuve, JETON_DE_CARGO_A_DEPLACER));
            };
            fermes.push(texte.to_string());
        }
        let personnel = personnel.filter(|personnel| personnel.is_absolute());
        for entree in &claude.lecture {
            let Some(chemin) = chemin_de_lecture(entree, personnel) else { continue };
            let lue = sans_casse(&chemin);
            let rouvert = |jeton: &&PathBuf| {
                let sans = sans_casse(jeton);
                // Le même fichier peut être deux fois dans la liste, dont une par le dossier lu : il y reste fermé.
                let ferme = |autre: &PathBuf| autre.starts_with(&chemin) && sans_casse(autre) == sans;
                sans == lue || (sans.starts_with(&lue) && !jeton.starts_with(&chemin))
            };
            let Some(jeton) = jetons.iter().find(rouvert) else { continue };
            let vu = if sans_casse(jeton) == lue { "le nomme" } else { "nomme son dossier dans une autre casse" };
            let faute =
                format!("une lecture ne nomme pas {}, où cargo garde tes jetons, et {entree} {vu}", jeton.display());
            return Err(ligne_refusee(&claude.lieu(), &claude.nom, claude.ligne_lecture, Some("lecture"), &faute));
        }
        if let Some(bornes) = &mut claude.bornes {
            bornes.jetons = fermes;
        }
        Ok(())
    }

    /// Sous la sorte `commande` seulement, aucune entrée de `lecture` ne montre un fichier où un agent range ses clés
    /// (`.env`, `auth.json`) : la main de cette sorte tient la clé de son fournisseur et parle au réseau, et ne lit
    /// pas celles d'un autre agent. Chaque entrée, menée par `chemin_de_lecture` (`personnel` mène les `~/`), passe par
    /// `montre`, que `preparer` fait chercher sur le disque (`dossier::fichier_de_cles`) ; le premier fichier trouvé
    /// est le refus 6009, sur la ligne `lecture`, qui nomme l'entrée telle qu'écrite et le fichier. Un profil Claude
    /// Code, et une main brute, n'ont rien à refuser ici.
    pub(crate) fn sans_fichier_de_cles(
        &self,
        personnel: Option<&Path>,
        montre: impl Fn(&Path) -> Option<PathBuf>,
    ) -> Result<(), Refus> {
        let Sorte::Claude(claude) = &self.sorte else { return Ok(()) };
        if claude.conducteur.is_none() {
            return Ok(());
        }
        let personnel = personnel.filter(|personnel| personnel.is_absolute());
        for entree in &claude.lecture {
            let Some(fichier) = chemin_de_lecture(entree, personnel).and_then(|chemin| montre(&chemin)) else {
                continue;
            };
            let faute = format!(
                "under `sorte = commande`, `lecture` names neither a file called `.env` or `auth.json`, where agents \
                 keep keys, nor a folder with one at its root, and {entree} shows {}, or Lydite cannot tell that \
                 it is absent, as in a folder that it cannot list: name the folders the hand needs, \
                 without that file (Lydite looks for these two names only, and no deeper)",
                fichier.display()
            );
            return Err(ligne_refusee(&claude.lieu(), &claude.nom, claude.ligne_lecture, Some("lecture"), &faute));
        }
        Ok(())
    }

    /// Lit au lancement la clé du fournisseur du profil, dans la variable d'environnement que `cle` nomme : `lire` la
    /// cherche par son nom, que `preparer` fait lire dans l'environnement, pour qu'aucun test n'y touche. Absente, qui
    /// n'est pas de l'UTF-8, vide ou blanche, c'est le refus 6027, dont la preuve nomme la variable et jamais sa
    /// valeur ; sous la sorte `commande`, elle ne la nomme pas non plus, car une clé collée à la place d'un nom, en
    /// majuscules et en chiffres, se lit comme lui ; et, aucune main de cette sorte ne partant, la correction dit que
    /// la poser ne suffirait pas.
    /// Tant que la clé n'est pas lue, la main d'un profil qui nomme un fournisseur ne part pas (voir
    /// [`Profil::demande`]). Sans fournisseur, comme pour une main brute, il n'y a rien à lire.
    pub(crate) fn fournir(&mut self, lire: impl Fn(&str) -> Option<OsString>) -> Result<(), Refus> {
        let Sorte::Claude(claude) = &mut self.sorte else { return Ok(()) };
        let lieu = claude.lieu();
        let Some(fournisseur) = &mut claude.fournisseur else { return Ok(()) };
        let (nom, hote) = (fournisseur.cle.clone(), fournisseur.hote.clone());
        let commande = claude.conducteur.is_some();
        let correction = if commande {
            format!(
                "Launch under a profile of the kind `claude`. Setting this variable would not start a hand: this \
                 version starts none of the kind `commande` (6042). With it set, `lydite doctor {0}` tries the \
                 conductor, without giving it the key. `lydite rehearse {0} --plan <file> --reference <commit>` plays \
                 a plan without a hand, and without the key.",
                claude.nom
            )
        } else {
            format!(
                "Pose {nom} dans l'environnement de Lydite, à la clé du fournisseur {hote} (sa valeur ne s'écrit \
                 jamais dans le profil), puis relance."
            )
        };
        let refus = |motif: &str, motif_anglais: &str| {
            let preuve = if commande {
                format!(
                    "{lieu}: the environment variable that `cle` names {motif_anglais} (its name is not repeated \
                     here, in case a key was pasted in its place)"
                )
            } else {
                format!("{lieu} : la variable d'environnement {nom}, que cle nomme, {motif}")
            };
            Refus::new(Code::Fournisseur, preuve, correction.as_str())
        };
        let Some(valeur) = lire(&nom) else { return Err(refus("n'est pas posée", "is not set")) };
        let Ok(valeur) = valeur.into_string() else { return Err(refus("n'est pas de l'UTF-8", "is not UTF-8")) };
        if valeur.trim().is_empty() {
            return Err(refus("est vide", "is empty"));
        }
        fournisseur.valeur = Some(valeur);
        Ok(())
    }

    /// Le conducteur d'une main de la sorte `commande` : le programme qui le fait tourner, son fichier, et le SHA-256
    /// que l'humain a accepté, `None` tant que [`Profil::garder_le_conducteur`] ne l'a pas lu. `None` pour toute autre
    /// main.
    pub(crate) fn conducteur(&self) -> Option<(&str, &Path, Option<&str>)> {
        let Sorte::Claude(claude) = &self.sorte else { return None };
        let conducteur = Path::new(claude.conducteur.as_ref()?);
        Some((claude.programme.as_str(), conducteur, claude.conducteur_accepte.as_deref()))
    }

    /// La clé que tient une main de la sorte `commande`, sans ses blancs : Lydite la cherche dans ce qu'elle
    /// laisse, et ne la coupe jamais en deux (`cles::queue_sans_couper`). Vide pour toute autre main.
    pub(crate) fn cle_a_chercher(&self) -> &str {
        self.commande().and(self.fournisseur()).map_or("", |fournisseur| fournisseur.cle.trim())
    }

    /// Le nom de l'hôte à qui parle la main, sans son port : le filtre du réseau permet un nom. `None` sans
    /// fournisseur.
    pub(crate) fn hote_du_modele(&self) -> Option<&str> {
        let Sorte::Claude(claude) = &self.sorte else { return None };
        claude.fournisseur.as_ref().map(|fournisseur| nom_d_hote(&fournisseur.hote))
    }

    /// Sous la sorte `commande`, le conducteur est celui que l'humain a accepté : `accepte` lit le SHA-256 que `lydite
    /// accept` a écrit à côté du profil ([`ACCORD_DU_CONDUCTEUR`], `None` s'il est absent), `vu` celui du fichier
    /// d'aujourd'hui. Sans accord, ou sans fichier de profil à côté duquel le lire, c'est le refus 6011 ; changé, ou
    /// illisible, le refus 6012. L'accord lu reste au profil : `muree` le recompare avant chaque main. Rien à garder
    /// pour toute autre main.
    pub(crate) fn garder_le_conducteur(
        &mut self,
        accepte: impl Fn(&Path) -> Result<Option<String>, Refus>,
        vu: impl Fn(&Path) -> Result<String, String>,
    ) -> Result<(), Refus> {
        let Sorte::Claude(claude) = &mut self.sorte else { return Ok(()) };
        let Some(conducteur) = &claude.conducteur else { return Ok(()) };
        let accepter = format!(
            "then accept the profile again: lydite accept {}. This version still starts no hand of the kind \
             `commande` (6042).",
            claude.nom
        );
        let relire = format!("{conducteur}, the script that is to receive your provider's key, {accepter}");
        let garde = claude.fichier.as_ref().map(|fichier| fichier.with_extension(ACCORD_DU_CONDUCTEUR));
        let accepte = garde.map_or(Ok(None), |garde| accepte(&garde))?;
        let vu = vu(Path::new(conducteur));
        let Some(accepte) = accepte else {
            let (absent, lire) = match vu {
                Ok(_) => (String::new(), "Read"),
                Err(vu) => (format!(", and cannot be read: {vu}"), "Put in place, or make readable, then read"),
            };
            let preuve =
                format!("the conductor {conducteur} of the profile {} has no accepted fingerprint{absent}", claude.nom);
            return Err(Refus::new(Code::ProfilNonAccepte, preuve, format!("{lire} {relire}")));
        };
        let (change, correction) = match vu {
            Ok(vu) if vu == accepte => {
                claude.conducteur_accepte = Some(accepte);
                return Ok(());
            }
            Ok(vu) => (
                format!("has changed: accepted fingerprint {accepte}, fingerprint read {vu}"),
                format!("Read {relire}"),
            ),
            // Accepter de nouveau effacerait un accord encore bon : le remettre suffit.
            Err(vu) => (
                format!("cannot be read: {vu}"),
                format!(
                    "Put {conducteur} back, or make it readable: if its content is the one you accepted, nothing is to \
                     be accepted again. If another script is to take its place, read it, {accepter}"
                ),
            ),
        };
        Err(Refus::new(Code::ProfilChange, format!("the conductor {conducteur} {change}"), correction))
    }

    /// La preuve est prêtée à la main, qui peut la jouer elle-même : voir `pret`. Une main brute n'a rien de prêté.
    pub(crate) fn prete(&self, verifier: Option<&str>) -> bool {
        matches!(self.sorte, Sorte::Claude(_)) && verifier.and_then(pret).is_some()
    }

    /// Le profil exige le mur, que sa preuve se rejoue par srt ([`Profil::rejeu`]) ou par le mur natif (`mur = natif`).
    /// Une main brute ne l'exige pas.
    pub(crate) fn exige(&self) -> bool {
        self.mur_du_rejeu() != MurDuRejeu::Aucun
    }

    /// Vrai si le profil permet des domaines à ses commandes (une ligne `reseau`).
    pub(crate) fn permet_des_domaines(&self) -> bool {
        matches!(&self.sorte, Sorte::Claude(claude) if !claude.reseau.is_empty())
    }

    /// Le mur qui rejoue la preuve du profil : aucun sous un mur demandé et pour une main brute, srt sous `mur =
    /// exige`, le mur natif de Lydite sous `mur = natif`.
    pub(crate) fn mur_du_rejeu(&self) -> MurDuRejeu {
        match &self.sorte {
            Sorte::Claude(claude) => match claude.mur {
                Mur::Exige => MurDuRejeu::Srt,
                Mur::Demande => MurDuRejeu::Aucun,
                Mur::Natif => MurDuRejeu::Natif,
            },
            Sorte::Brute(_) => MurDuRejeu::Aucun,
        }
    }

    /// Le programme qui rejoue la preuve sous un mur exigé, `srt` sinon : `preparer` y pose `LYDITE_SRT`, et un test
    /// son faux srt, sans toucher à l'environnement. Une main brute n'a pas de mur.
    pub(crate) fn avec_srt(&mut self, srt: OsString) {
        if let Sorte::Claude(claude) = &mut self.sorte {
            claude.srt = srt;
        }
    }

    /// Le fichier réel de l'exécutable de Lydite, que `preparer` résout une fois : sous un mur exigé, les commandes de
    /// la main et du rejeu le lisent (le fichier seul, jamais son dossier), car un `lydite` sous le dossier personnel,
    /// fermé, ne se lancerait pas. Un test le pose sans toucher à l'environnement. Une main brute n'a rien à prêter.
    pub(crate) fn avec_lydite(&mut self, lydite: PathBuf) {
        if let Sorte::Claude(claude) = &mut self.sorte {
            claude.lydite = Some(lydite);
        }
    }

    /// Sous un mur exigé, ce qui rejoue une preuve dans `worktree` : le programme srt, un fichier de réglages neuf du
    /// dossier de Kraken, `srt-<lot>.json`, et ce qu'il porte, toutes ses clés écrites, même vides, car srt refuse un
    /// fichier incomplet :
    ///
    /// ```text
    /// {"filesystem":{"denyRead":[…],"allowRead":[…],"allowWrite":["<worktree>","<temporaire>"],
    /// "denyWrite":["<git commun>"]},"network":{"allowedDomains":[<reseau>…],"deniedDomains":[]}}
    /// ```
    ///
    /// `denyRead`, `allowRead` et `allowedDomains` sont ceux du `--settings` d'une main posée dans `worktree` (voir
    /// [`Profil::demande`]), qui écrit dans son dossier de travail ; `temporaire`, le dossier temporaire du worktree
    /// (`bac::temporaire_de`), s'ouvre aussi en écriture ; le git commun du dépôt visé, lu, se ferme en écriture,
    /// comme la règle `Edit(<git commun en règle>/**)` de la main le ferme à son bac à sable. Fait constaté : Claude
    /// Code y met ses sockets de pont (`<dossier temporaire>/claude-http-<16 hex>.sock`) et donne à ses commandes
    /// `<dossier temporaire>/claude-<uid>` en `TMPDIR`. `None` sous un mur demandé et pour une main brute : la preuve
    /// se rejoue par la coquille. Sous `mur = natif`, le mur natif ne lit pas de réglages de srt, il lit les règles de
    /// [`Profil::listes_du_mur`] et rejoue par ses propres moyens ([`Profil::mur_du_rejeu`]) : demander ici des
    /// réglages de srt est une erreur, et non `None` (qui voudrait dire « la coquille, sans mur »), si bien qu'aucune
    /// preuve ne se rejoue hors d'un mur par cette porte. Un mur exigé, de srt ou natif, que `borner` n'a pas borné
    /// est aussi une erreur : la preuve ne se rejoue pas.
    pub(crate) fn rejeu(&self, worktree: &Path, temporaire: &Path) -> Result<Option<Srt>, String> {
        let Some((claude, bornes, listes)) = self.mur_exige(worktree, temporaire)? else { return Ok(None) };
        if claude.mur == Mur::Natif {
            return Err("`mur = natif` n'a pas de réglages de srt : le mur natif rejoue la preuve, sans srt".into());
        }
        let reglages = format!(
            concat!(
                r#"{{"filesystem":{{"denyRead":{fermes},"allowRead":{lus},"allowWrite":{ecrits},"#,
                r#""denyWrite":{refuses}}},"#,
                r#""network":{{"allowedDomains":{domaines},"deniedDomains":[]}}}}"#,
            ),
            fermes = tableau(listes.fermes),
            lus = tableau(listes.lus),
            ecrits = tableau(listes.ecrits),
            refuses = tableau(listes.refuses),
            domaines = tableau(listes.domaines),
        );
        Ok(Some(Srt {
            programme: claude.srt.clone(),
            fichier: Path::new(&bornes.dossier).join(format!("{DEBUT_SRT}{}.json", lot())),
            reglages,
            temporaire: temporaire.into(),
        }))
    }

    /// Sous un mur exigé, les listes de règles que [`Profil::rejeu`] met dans les réglages de srt, pour le même
    /// `worktree` et le même `temporaire` : `denyRead`, `allowRead`, `allowWrite` et `denyWrite`, telles quelles
    /// (chemins avec leur `~` en tête, non dépliés), et les domaines permis. `None` sous un mur demandé et pour une
    /// main brute ; un mur exigé que `borner` n'a pas borné est une erreur, comme pour `rejeu`.
    pub(crate) fn listes_du_mur(&self, worktree: &Path, temporaire: &Path) -> Result<Option<ListesDuMur>, String> {
        Ok(self.mur_exige(worktree, temporaire)?.map(|(_, _, listes)| listes))
    }

    /// Le dossier de Lydite que `borner` a posé sur une main Claude, tel qu'il est écrit dans `denyRead` : là où le mur
    /// natif range le journal de son filtre réseau. `None` pour une main brute et pour un profil que `borner` n'a pas
    /// borné.
    pub(crate) fn dossier_de_lydite(&self) -> Option<&Path> {
        let Sorte::Claude(claude) = &self.sorte else { return None };
        claude.bornes.as_ref().map(|bornes| Path::new(&bornes.dossier))
    }

    /// Ce que le mur exigé du profil tient pour `worktree` et `temporaire` : la main Claude, ses bornes, et ses listes.
    /// `None` sous un mur demandé et pour une main brute.
    fn mur_exige(&self, worktree: &Path, temporaire: &Path) -> Result<Option<(&Claude, &Bornes, ListesDuMur)>, String> {
        let Sorte::Claude(claude) = &self.sorte else { return Ok(None) };
        if claude.mur == Mur::Demande {
            return Ok(None);
        }
        let Some(bornes) = &claude.bornes else {
            return Err("le mur est exigé, et le profil n'est pas borné : la preuve ne se rejoue pas".into());
        };
        let (fermes, lus, domaines) = claude.regles(bornes, worktree);
        let ecrits = [worktree, temporaire].map(|chemin| chemin.to_string_lossy().into_owned()).to_vec();
        let listes = ListesDuMur { fermes, lus, ecrits, refuses: vec![bornes.git_commun.clone()], domaines };
        Ok(Some((claude, bornes, listes)))
    }

    /// La ligne de commande d'une tentative dans `bac`, et sa déclaration ; pure, deux appels rendent la même. Une
    /// main brute part telle quelle, sans rien déclarer. Une main Claude que `borner` n'a pas bornée ne part pas : son
    /// argv est vide ; ni celle d'un profil qui nomme un fournisseur, tant que `fournir` n'a pas lu sa clé. Le
    /// fournisseur ne change ni l'argv ni les réglages : la main parle à l'URL de son `api` par son environnement
    /// (voir [`Profil::fournisseur`]), et sa déclaration en dit l'hôte. Une main de la sorte `commande` a toujours un
    /// argv vide : la porte de `mener::preparer` la refuse avant (6042), et `partir` ne lance pas une ligne vide, si
    /// bien que ce chemin, qui n'a pas de mur, ne la lance jamais. Elle ne part que par `muree::jouer`, qui la mure, et
    /// déclare ses règles une fois bornée, sa clé lue et son conducteur accepté. Une main Claude bornée :
    ///
    /// `<programme> -p --input-format stream-json --output-format stream-json --verbose --permission-mode acceptEdits
    /// --permission-prompts none --strict-mcp-config [--mcp-config <mcp>] --setting-sources user --model <m>
    /// --settings <json> --max-budget-usd <plafond> [--effort <effort>]`
    ///
    /// - `--max-budget-usd` porte le `plafond` du profil : passé ce plafond, Claude Code arrête la main ;
    /// - `--effort <effort>` suit, et ne part que si le profil pose l'effort de la tentative (`effort`, ou
    ///   `effort_relance` à la relance) : sans clé, l'argv ne change pas et Claude Code prend son défaut ;
    /// - `<m>` vaut `modele`, ou `relance` à la relance ; il s'écrit toujours, car sans lui la main tourne sur Opus ;
    /// - `--permission-mode acceptEdits` l'emporte sur un `defaultMode` de `--settings` ou du dépôt visé, et garde les
    ///   outils de fichiers au bac ; avec `--permission-prompts none`, ce qui demanderait une permission est refusé,
    ///   jamais demandé ;
    /// - `--strict-mcp-config` écarte les serveurs MCP de l'humain, et `--mcp-config` ne part qu'avec `mcp`, dont la
    ///   déclaration porte les noms des serveurs (voir [`serveurs`]) ;
    /// - `--setting-sources user` écarte les réglages du dépôt visé, `.claude/settings.json` et
    ///   `.claude/settings.local.json` (leur `env`, leur `apiKeyHelper`, leurs règles) : la main ne les charge plus, et
    ///   le `CLAUDE.md` du dépôt visé n'est pas lu non plus (constaté avec Claude Code 2.1.317) ;
    /// - aucun `--tools` : la main a tout l'ensemble par défaut de la version installée, moins ce que `deny` ferme ;
    /// - `<json>` reste une chaîne (cassée, elle arrête la main ; un fichier cassé serait ignoré en silence), compacte,
    ///   ses clés dans cet ordre et ses chaînes écrites par `json::chaine` :
    ///   ```text
    ///   {"sandbox":{"enabled":true,"failIfUnavailable":<mur exigé>,"autoAllowBashIfSandboxed":true,
    ///   "allowUnsandboxedCommands":false,<exclues>
    ///   "filesystem":{"denyRead":["~/","<dossier>",<config>,<gh>],"allowRead":["<bac>","<git commun>",<lecture>…]},
    ///   "network":{"allowedDomains":[<reseau>…],"strictAllowlist":true},
    ///   "credentials":{"envVars":[{"name":"ANTHROPIC_API_KEY","mode":"deny"},
    ///   {"name":"ANTHROPIC_AUTH_TOKEN","mode":"deny"}]}},
    ///   "permissions":{"allow":["Skill","Workflow","ExitPlanMode",<WebFetch(domain:<d>)>…,<sortants déclarés>…,
    ///   <mcp__<serveur> déclarés>…,<prêt de la preuve>…],"deny":[
    ///   <"Edit(<bac en règle>/**/<nom protégé d'office>)", "/**" de plus pour un dossier>…,<sortants non déclarés>…,
    ///   "Edit(<dossier en règle>/fil.jsonl)","Edit(<dossier en règle>/profils/**)",
    ///   "Read(<dossier en règle>/srt-*.json)","Edit(<dossier en règle>/srt-*.json)",
    ///   <"Read(<connexion en règle>/.credentials.json)","Edit(<connexion en règle>/.credentials.json)">…,
    ///   <"Read(<gh en règle>/hosts.yml)","Edit(<gh en règle>/hosts.yml)">,
    ///   "Edit(<git commun en règle>/**)","Bash(git commit:*)","Bash(git commit *)","PowerShell(git commit:*)",
    ///   "PowerShell(git commit *)",<"Edit(<bac en règle>/<chemin protégé>)", ou pour un dossier
    ///   "Edit(<bac en règle>/<dossier>/**)">…]},
    ///   "disableAllHooks":true,"autoMemoryEnabled":false}
    ///   ```
    ///   `autoAllowBashIfSandboxed` est vrai sous tous les murs : sans lui, Claude Code demande un accord pour une
    ///   commande du bac à sable depuis la 2.1.324, et personne ne répond à une main, qui se la voit refuser.
    ///   `credentials` ferme aux commandes du bac à sable la clé du fournisseur et un jeton hérité, que la main tient
    ///   de son environnement (constaté avec Claude Code 2.1.317 : sans la règle, une commande les lit).
    ///   `<exclues>` n'est rien, sauf sous un mur demandé quand un morceau de la preuve est prêté :
    ///   `"excludedCommands":[<morceaux prêtés>…],`, les morceaux des règles du prêt, dans leur ordre. Sous un mur
    ///   demandé, la preuve prêtée tourne ainsi hors du bac à sable de Claude Code, comme Kraken la rejoue ensuite :
    ///   sans bac à sable (sous Windows), `allowUnsandboxedCommands` faux la refuserait sinon à la main, même permise
    ///   par sa règle. Sous un mur exigé, elle reste dans le bac à sable. `allowUnsandboxedCommands`
    ///   reste faux partout : vrai, il ouvrirait la sortie du bac à sable à toute commande permise, lectures comprises.
    ///   Les sortants s'y suivent dans l'ordre de `SORTANTS`. Une valeur mal typée ferait ignorer tout le
    ///   `--settings`, une règle mal formée tomberait seule, sans un mot : seul le constat le voit, et l'égalité exacte
    ///   des tests garde l'orthographe. Les deux `Edit(...)` ferment l'écriture du fil et des profils, quoi qu'ouvrent
    ///   d'autres réglages, car un refus l'emporte ; `Read(...)` et `Edit(...)` ferment aux outils de la main les
    ///   réglages de srt du rejeu, `srt-<lot>.json` (voir [`Profil::rejeu`]) ; de même, pour chaque dossier de
    ///   connexion de Claude que `borner` a posé, `Read(...)` et `Edit(...)` ferment aux outils de la main son fichier
    ///   de connexion, `.credentials.json`, et pour le dossier de configuration de gh, `<gh>`, que `borner` a posé
    ///   s'il est nommé, son fichier de jeton, `hosts.yml` ; `<gh>` n'est rien sinon. Ces règles ne valent pas pour
    ///   les commandes : `denyRead` ferme donc, après le dossier de Lydite, le dossier de connexion de Claude que
    ///   nomme `CLAUDE_CONFIG_DIR`, `<config>`, tel quel, puis `<gh>`, puis, à la fin, les fichiers où cargo garde ses
    ///   jetons (voir [`Profil::fermer_les_jetons`]), un à un, s'il y en a ; `<config>` n'est rien sans
    ///   `CLAUDE_CONFIG_DIR`, car `~/` ferme déjà le `.claude` du dossier personnel.
    ///   Le dernier `Edit(...)` ferme le git commun du dépôt visé, que le bac à sable de Claude Code ouvre d'office en
    ///   écriture à une main posée dans un worktree : il le reprend en `denyWrite`, et les commandes ne l'écrivent pas.
    ///   Sans `autoMemoryEnabled` faux, une main posée dans un worktree prendrait pour mémoire celle du dépôt
    ///   principal, hors du bac. `lecture` ne va qu'à `allowRead`, pour les commandes : un dossier de travail de plus
    ///   ouvrirait aussi les éditions.
    ///
    /// `consigne` est le fichier des leçons que la main reçoit (voir `dossier::ecrire_consigne`) : l'argv de
    /// la main Claude porte alors, après `--settings`, `--append-system-prompt-file <chemin>`. Une main brute n'en
    /// reçoit pas.
    pub(crate) fn demande_avec(
        &self,
        bac: &Path,
        verifier: Option<&str>,
        relance: bool,
        consigne: Option<&Path>,
    ) -> Demande {
        let claude = match &self.sorte {
            Sorte::Brute(argv) => return Demande { argv: argv.clone(), declaration: None },
            Sorte::Claude(claude) => claude,
        };
        if claude.conducteur.is_some() {
            return Demande { argv: Vec::new(), declaration: claude.declaration_de_commande(bac, relance) };
        }
        // Sans la clé de son fournisseur, une main parlerait à son URL avec les identifiants de l'humain : elle ne
        // part pas.
        let sans_cle = claude.fournisseur.as_ref().is_some_and(|fournisseur| fournisseur.valeur.is_none());
        let Some(bornes) = claude.bornes.as_ref().filter(|_| !sans_cle) else {
            return Demande { argv: Vec::new(), declaration: None };
        };
        // Une règle `Edit` par chemin protégé, dans le bac : un bac qu'une règle ne sait pas écrire ne ferait pas
        // tomber ces règles seules, en silence, et la main ne part pas.
        let Ok((d_office, protegees)) = protegees(&self.proteges, bac) else {
            return Demande { argv: Vec::new(), declaration: None };
        };
        let modele = if relance { &claude.relance } else { &claude.modele };
        let effort = if relance { &claude.effort_relance } else { &claude.effort };
        let declare = |sortant: &str| claude.outils.iter().any(|outil| outil == sortant);
        let pretes = verifier.and_then(pret).unwrap_or_default();
        let allow = PERMIS
            .iter()
            .map(|permis| permis.to_string())
            .chain(claude.reseau.iter().map(|domaine| format!("WebFetch(domain:{domaine})")))
            .chain(SORTANTS.iter().filter(|sortant| declare(sortant)).map(|sortant| sortant.to_string()))
            .chain(claude.outils.iter().filter(|outil| outil.starts_with("mcp__")).cloned())
            .chain(pretes.iter().flat_map(|morceau| [format!("Bash({morceau})"), format!("PowerShell({morceau})")]));
        let connexion =
            |regle: &String, fichier: &str| ["Read", "Edit"].map(|outil| format!("{outil}({regle}/{fichier})"));
        let deny = d_office
            .into_iter()
            .chain(SORTANTS.iter().filter(|sortant| !declare(sortant)).map(|sortant| sortant.to_string()))
            .chain([FIL.to_string(), format!("{PROFILS}/**")].map(|garde| format!("Edit({}/{garde})", bornes.regle)))
            .chain(["Read", "Edit"].map(|outil| format!("{outil}({}/{DEBUT_SRT}*.json)", bornes.regle)))
            .chain(bornes.connexions.iter().flat_map(|regle| connexion(regle, ".credentials.json")))
            .chain(bornes.gh.iter().flat_map(|(_, regle)| connexion(regle, JETON_DE_GH)))
            .chain([format!("Edit({}/**)", bornes.commun)])
            .chain(COMMIT_REFUSE.map(String::from))
            .chain(protegees);
        let (fermes, lus, domaines) = claude.regles(bornes, bac);
        // raccourci : sous un mur demandé et actif, la preuve prêtée tourne hors du mur pendant le travail de la main,
        // ce que personne n'a joué sous Linux ; monter (la laisser dans le bac à sable quand il est actif) si une vraie
        // main Linux sous le mur le montre utile
        let exclues = if claude.mur != Mur::Demande || pretes.is_empty() {
            String::new()
        } else {
            format!(r#""excludedCommands":{},"#, tableau(pretes.iter().copied().map(String::from)))
        };
        let reglages = format!(
            concat!(
                r#"{{"sandbox":{{"enabled":true,"failIfUnavailable":{mur},"autoAllowBashIfSandboxed":true,"#,
                r#""allowUnsandboxedCommands":false,"#,
                r#"{exclues}"filesystem":{{"denyRead":{fermes},"allowRead":{lus}}},"#,
                r#""network":{{"allowedDomains":{domaines},"strictAllowlist":true}},"#,
                r#""credentials":{{"envVars":[{{"name":"ANTHROPIC_API_KEY","mode":"deny"}},"#,
                r#"{{"name":"ANTHROPIC_AUTH_TOKEN","mode":"deny"}}]}}}},"#,
                r#""permissions":{{"allow":{allow},"deny":{deny}}},"disableAllHooks":true,"autoMemoryEnabled":false}}"#,
            ),
            mur = claude.mur != Mur::Demande,
            exclues = exclues,
            fermes = tableau(fermes),
            lus = tableau(lus),
            domaines = tableau(domaines),
            allow = tableau(allow),
            deny = tableau(deny),
        );
        let mut argv = Vec::from(
            [
                claude.programme.as_str(),
                "-p",
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--verbose",
                "--permission-mode",
                MODE_DES_EDITIONS,
                "--permission-prompts",
                "none",
                "--strict-mcp-config",
            ]
            .map(String::from),
        );
        if let Some(mcp) = &claude.mcp {
            argv.extend(["--mcp-config".to_string(), mcp.clone()]);
        }
        argv.extend(["--setting-sources", "user", "--model"].map(String::from));
        argv.extend([modele.clone(), "--settings".to_string(), reglages.clone()]);
        // raccourci : pour un profil qui nomme un autre fournisseur (`api`), Claude Code compte les jetons à ses prix à
        // lui (4 et 20 dollars le million pour `deepseek-flash`, `protocole/exemples/result-deepseek.json`) ; avec un
        // modèle moins cher, le plafond tombe trop tôt, avec un plus cher, trop tard. Monter vers un compte de Lydite
        // au prix du profil (`prix`) si une main s'y arrête à tort.
        argv.extend(["--max-budget-usd".to_string(), self.plafond()]);
        if let Some(effort) = effort {
            argv.extend(["--effort".to_string(), effort.clone()]);
        }
        if let Some(consigne) = consigne {
            argv.extend(["--append-system-prompt-file".to_string(), consigne.to_string_lossy().into_owned()]);
        }
        let declaration = Declaration {
            profil: claude.nom.clone(),
            empreinte: claude.empreinte.clone(),
            commande: false,
            modele: modele.clone(),
            effort: effort.clone(),
            mur: claude.mur,
            reglages,
            mcp: claude.mcp.as_deref().and_then(serveurs),
            fournisseur: claude.fournisseur.as_ref().map(|fournisseur| fournisseur.hote.clone()),
        };
        Demande { argv, declaration: Some(declaration) }
    }

    /// [`Profil::demande_avec`], sans leçon.
    pub(crate) fn demande(&self, bac: &Path, verifier: Option<&str>, relance: bool) -> Demande {
        self.demande_avec(bac, verifier, relance, None)
    }

    /// Vrai pour une main nue (`Profil::faux`), qui ne reçoit pas de leçon.
    pub(crate) fn nue(&self) -> bool {
        matches!(self.sorte, Sorte::Brute(_))
    }
}

impl Claude {
    /// Ce que déclare une main de la sorte `commande` posée dans `bac` ; `None` tant qu'elle ne peut pas partir : sans
    /// bornes, sans sa clé, ou sans conducteur accepté.
    fn declaration_de_commande(&self, bac: &Path, relance: bool) -> Option<Declaration> {
        let (bornes, fournisseur) = (self.bornes.as_ref()?, self.fournisseur.as_ref()?);
        let (conducteur, accepte) = (self.conducteur.as_ref()?, self.conducteur_accepte.as_ref()?);
        fournisseur.valeur.as_ref()?;
        let (fermes, lus, mut domaines) = self.regles(bornes, bac);
        domaines.push(nom_d_hote(&fournisseur.hote).into());
        let fichiers = json::objet(&[
            ("denyRead", tableau(fermes)),
            ("allowRead", tableau(lus)),
            ("allowWrite", tableau([bac.to_string_lossy().into_owned()])),
            ("denyWrite", tableau([bornes.git_commun.clone()])),
        ]);
        let reglages = json::objet(&[
            ("conductor", json::objet(&[("file", json::chaine(conducteur)), ("sha256", json::chaine(accepte))])),
            ("filesystem", fichiers),
            ("network", json::objet(&[("allowedDomains", tableau(domaines))])),
        ]);
        Some(Declaration {
            profil: self.nom.clone(),
            empreinte: self.empreinte.clone(),
            commande: true,
            modele: if relance { self.relance.clone() } else { self.modele.clone() },
            effort: None,
            mur: self.mur,
            reglages,
            mcp: None,
            fournisseur: Some(fournisseur.hote.clone()),
        })
    }

    /// Où le profil s'écrit, pour un refus : son fichier, ou le profil intégré.
    fn lieu(&self) -> String {
        self.fichier.as_ref().map_or_else(|| format!("le profil intégré « {} »", self.nom), |f| f.display().to_string())
    }

    /// Les règles de fichiers et de réseau d'une main posée dans `bac` : ce que ses commandes ne lisent pas (le dossier
    /// personnel, le dossier de Kraken, le dossier de connexion de Claude que nomme `CLAUDE_CONFIG_DIR` puis le
    /// dossier de configuration de gh, si l'un ou l'autre est nommé, puis les fichiers de jetons de cargo que
    /// [`Profil::fermer_les_jetons`] a posés, après le dossier de gh), ce qu'elles lisent (le bac, le git commun, puis,
    /// sous un mur exigé (`exige` ou `natif`) et si le profil a un exécutable de Lydite, ce fichier seul, jamais son
    /// dossier, puis `lecture`) et les domaines qu'elles joignent (`reseau`). Sous un mur demandé, l'exécutable n'y
    /// entre pas : la preuve prêtée sort du bac à sable par `excludedCommands`, et se lit déjà. Le `--settings` de la
    /// main, les réglages de srt du rejeu et les listes du mur natif les prennent ici.
    fn regles(&self, bornes: &Bornes, bac: &Path) -> (Vec<String>, Vec<String>, Vec<String>) {
        let config = bornes.config.iter().cloned();
        let gh = bornes.gh.iter().map(|(gh, _)| gh.clone());
        let jetons = bornes.jetons.iter().cloned();
        let fermes = ["~/".to_string(), bornes.dossier.clone()].into_iter().chain(config).chain(gh).chain(jetons);
        let fermes = fermes.collect();
        let lydite = self.lydite.iter().filter(|_| !matches!(self.mur, Mur::Demande));
        let lydite = lydite.map(|lydite| lydite.to_string_lossy().into_owned());
        let lus = [bac.to_string_lossy().into_owned(), bornes.git_commun.clone()].into_iter();
        (fermes, lus.chain(lydite).chain(self.lecture.clone()).collect(), self.reseau.clone())
    }
}

/// Les règles `Edit` dans `bac` de ce qui est protégé d'office, puis des chemins `proteges` du profil :
/// `Edit(<bac>/<fichier>)`, ou `Edit(<bac>/<dossier>/**)` pour un dossier (fini par `/`), chacune par
/// [`regle_de_chemin`]. Celles de [`PROTEGES_D_OFFICE`] sont sous `<bac>/**/`, qui vaut pour la racine comme pour tout
/// sous-dossier. `Err` si le bac n'a pas de règle.
///
/// Sous Linux, le bac à sable de Claude Code ne tient pas un joker au milieu d'un chemin (sa doc, lue le 01/01/2027) :
/// ces règles-là y ferment les outils d'édition, pas les commandes, que 7018 voit à la fin de la tentative et au gel.
/// Les écrire aussi sans joker, à la racine, ferait poser au mur une butée vide à chaque nom absent, que la main et sa
/// preuve verraient. Un profil qui nomme `AGENTS.md` dans `proteges` a la règle sans joker, que le mur tient.
fn protegees(proteges: &[String], bac: &Path) -> Result<(Vec<String>, Vec<String>), ()> {
    let regle = bac.to_str().ok_or(()).and_then(|bac| regle_de_chemin(bac, cfg!(windows)).map_err(|_| ()))?;
    let en_edit = |chemin: &str| match chemin.strip_suffix('/') {
        Some(dossier) => format!("Edit({regle}/{dossier}/**)"),
        None => format!("Edit({regle}/{chemin})"),
    };
    let d_office = PROTEGES_D_OFFICE.iter().map(|nom| en_edit(&format!("**/{nom}"))).collect();
    Ok((d_office, proteges.iter().map(|chemin| en_edit(chemin)).collect()))
}

/// Ce qui rejoue une preuve sous un mur exigé (voir [`Profil::rejeu`]).
#[derive(Debug)]
pub(crate) struct Srt {
    /// Le programme : `LYDITE_SRT`, que `preparer` lit, sinon `srt`.
    pub(crate) programme: OsString,
    /// Le fichier de réglages, neuf, dans le dossier de Kraken : hors de la portée des mains.
    pub(crate) fichier: PathBuf,
    pub(crate) reglages: String,
    /// Le dossier temporaire du rejeu (`bac::temporaire_de`), ouvert en écriture.
    pub(crate) temporaire: PathBuf,
}

/// Les règles du mur exigé d'un rejeu (voir [`Profil::listes_du_mur`]), telles que le JSON de srt les porte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ListesDuMur {
    /// `denyRead`.
    pub(crate) fermes: Vec<String>,
    /// `allowRead`.
    pub(crate) lus: Vec<String>,
    /// `allowWrite` : le worktree, puis son dossier temporaire.
    pub(crate) ecrits: Vec<String>,
    /// `denyWrite` : le git commun.
    pub(crate) refuses: Vec<String>,
    /// `allowedDomains`, qui ne sont pas des chemins : le mur natif les donne à son filtre réseau.
    pub(crate) domaines: Vec<String>,
}

/// Le profil `nom` lu de son texte, au format de l'en-tête, sans rien lire d'autre : `chemin` est son fichier, `None`
/// pour le profil intégré, et `kraken_claude` la valeur de `LYDITE_CLAUDE`, programme d'un profil qui n'en nomme
/// pas. Une ligne fausse est le refus 6009, qui la nomme par `<chemin>:<n>` et sa clé, avec la règle de son cas, sans
/// la recopier (voir [`ligne_refusee`]) ; un profil qui ne dit pas sa sorte, le refus 6010. Un fournisseur mal donné
/// (voir `api` et `cle`) est le refus 6027 : une URL qui n'est pas en https, un nom hors de `[A-Z0-9_]`, une des deux
/// clés seule, `prix` ou `api_relecteur` sans elles. Il ne lit pas l'environnement : la clé se lit au lancement, par
/// [`Profil::fournir`].
///
/// La sorte `commande` se reconnaît avant la première ligne jugée : celle dont la clé est `sorte`, où qu'elle soit,
/// donne sa valeur, et chaque ligne se juge selon elle, même écrite avant. Sous cette sorte, une clé de Claude Code
/// (`DE_CLAUDE_CODE`) est le refus 6009 de sa ligne, comme un modèle hors de `[A-Za-z0-9._:/-]`, un prix nul à
/// l'entrée et à la sortie, un `mur` autre que
/// `natif`, un hôte de `api` qui est une adresse IP ou la machine elle-même (6027), et un `reseau` qui nomme une
/// adresse IP ou l'hôte de `api`. Après la lecture, les clés de `DE_COMMANDE` que le texte ne donne pas sont le refus
/// 6010, toutes d'un coup, puis le modèle sans prix de `modele`, de `relance` et de `relecteur`. `conducteur` ne va
/// qu'avec cette sorte, et seul il la dit à la structure.
pub(crate) fn lire(
    nom: &str,
    texte: &str,
    chemin: Option<&Path>,
    kraken_claude: Option<&str>,
) -> Result<Profil, Refus> {
    let mut claude = Claude {
        nom: nom.into(),
        fichier: chemin.map(Path::to_path_buf),
        garde_integree: None,
        empreinte: empreinte(texte),
        programme: kraken_claude.unwrap_or("claude").into(),
        conducteur: None,
        conducteur_accepte: None,
        modele: "sonnet".into(),
        relance: "sonnet".into(),
        decoupeur: "opus".into(),
        relecteur: "opus".into(),
        effort: None,
        effort_relance: None,
        effort_decoupeur: None,
        effort_relecteur: None,
        efforts_permis: None,
        fournisseur: None,
        relecteur_chez_anthropic: false,
        cle_retiree: None,
        prix: Vec::new(),
        mur: Mur::Exige,
        outils: Vec::new(),
        mcp: None,
        reseau: Vec::new(),
        lecture: Vec::new(),
        ligne_lecture: 0,
        bornes: None,
        srt: "srt".into(),
        lydite: None,
    };
    let lieu = claude.lieu();
    let refusee = |n: usize, cle: Option<&'static str>, regle: &str| ligne_refusee(&lieu, nom, n, cle, regle);
    let (mut delai_main, mut delai_preuve, mut sorte) = (DELAI_MAIN, DELAI_PREUVE, false);
    let mut plafond = PLAFOND_MAIN;
    let mut vues: Vec<&str> = Vec::new();
    let mut ligne_outils = 0;
    // `api` (sa ligne, sa valeur, son hôte) et `cle` (sa ligne, sa valeur), réunies après la lecture.
    let (mut api, mut variable) = (None, None);
    let mut ligne_prix = 0;
    // La ligne de `api_relecteur`, 0 sans elle.
    let mut ligne_api_relecteur = 0;
    let mut proteges = vec![LECONS.to_string()];
    let mut mesure = Mesure::default();
    // La ligne de `reseau`, jugée après la lecture sous la sorte `commande`.
    let mut ligne_reseau = 0;
    let corps = texte.strip_prefix('\u{feff}').unwrap_or(texte);
    let commande = corps
        .split('\n')
        .find_map(|ligne| {
            let (cle, valeur) = ligne.strip_suffix('\r').unwrap_or(ligne).split_once('=')?;
            (cle.trim() == "sorte").then(|| valeur.trim() == "commande")
        })
        .unwrap_or(false);
    for (i, ligne) in corps.split('\n').enumerate() {
        let (n, ligne) = (i + 1, ligne.strip_suffix('\r').unwrap_or(ligne));
        if ligne.trim().is_empty() || ligne.trim_start().starts_with('#') {
            continue;
        }
        let Some((cle, valeur)) = ligne.split_once('=') else {
            return Err(refusee(n, None, "une ligne vaut « clé = valeur »"));
        };
        let (cle, valeur) = (cle.trim(), valeur.trim());
        if cle == "budget" {
            return Err(refusee(n, Some("budget"), "aucun budget : il rendrait la main sous-productive"));
        }
        let Some(cle) = CLES.into_iter().find(|connue| *connue == cle) else {
            return Err(refusee(n, None, &format!("la clé est une de celles-ci : {}", CLES.join(", "))));
        };
        let refus = |regle: &str| Err(refusee(n, Some(cle), regle));
        if vues.contains(&cle) {
            return refus("chaque clé s'écrit une fois");
        }
        vues.push(cle);
        if commande && DE_CLAUDE_CODE.contains(&cle) {
            return refus(&format!(
                "`{cle}` is a key of Claude Code, which a hand of the kind `commande` does not run"
            ));
        }
        if cle == "reseau" {
            ligne_reseau = n;
        }
        let elements: Vec<&str> =
            if LISTES.contains(&cle) { valeur.split(',').map(str::trim).collect() } else { vec![valeur] };
        if elements.iter().any(|element| element.is_empty() || element.starts_with('-')) {
            return refus("une valeur n'est ni vide ni en « - »");
        }
        let liste = || elements.iter().map(|element| element.to_string()).collect::<Vec<_>>();
        let modele = |modele: &str| nom_de_modele(modele, commande);
        let domaine = |domaine: &&str| domaine.bytes().all(|c| c.is_ascii_alphanumeric() || b".-".contains(&c));
        match cle {
            "sorte" if valeur == "claude" || valeur == "commande" => sorte = true,
            "sorte" => return refus("la sorte d'une main est claude ou commande"),
            "programme" if nom_nu(valeur) || Path::new(valeur).is_absolute() => claude.programme = valeur.into(),
            "programme" => return refus("un programme est un nom nu ou un chemin absolu"),
            "conducteur" if !commande => return refus("`conducteur` goes only with `sorte = commande`"),
            "conducteur" if Path::new(valeur).is_absolute() => claude.conducteur = Some(valeur.into()),
            "conducteur" => {
                return refus(
                    "`conducteur` is the absolute path of the script that `programme` runs: a relative one would \
                     name a file of the sandbox, which the hand can change",
                );
            }
            "modele" if modele(valeur) => claude.modele = valeur.into(),
            "relance" if modele(valeur) => claude.relance = valeur.into(),
            "decoupeur" if modele(valeur) => claude.decoupeur = valeur.into(),
            "relecteur" if modele(valeur) => claude.relecteur = valeur.into(),
            "modele" | "relance" | "decoupeur" | "relecteur" if commande => {
                let ecriture = ecriture_du_modele(commande);
                return refus(&format!("a model name is written in {ecriture}, as its provider gives it"));
            }
            "modele" | "relance" | "decoupeur" | "relecteur" => {
                return refus(
                    "un modèle s'écrit en [a-z0-9.-] : un alias (sonnet, haiku, opus) ou un nom complet \
                     (claude-sonnet-5-5)",
                );
            }
            "effort" | "effort_relance" | "effort_decoupeur" | "effort_relecteur" if !EFFORTS.contains(&valeur) => {
                return refus("un effort vaut low, medium, high, xhigh ou max");
            }
            "effort" => claude.effort = Some(valeur.into()),
            "effort_relance" => claude.effort_relance = Some(valeur.into()),
            "effort_decoupeur" => claude.effort_decoupeur = Some(valeur.into()),
            "effort_relecteur" => claude.effort_relecteur = Some(valeur.into()),
            "efforts_permis" if !elements.iter().all(|effort| EFFORTS.contains(effort)) => {
                return refus("efforts_permis liste des efforts parmi low, medium, high, xhigh et max");
            }
            "efforts_permis" => claude.efforts_permis = Some(liste()),
            "api" => match hote_de(valeur) {
                Some(hote) if commande && [adresse, mene_a_la_machine].iter().any(|vu| vu(nom_d_hote(hote))) => {
                    let regle = "under `sorte = commande`, the provider is a host name, neither an IP address nor \
                                 `localhost` or a name that ends in `.localhost`, and its last part is neither empty \
                                 nor a number";
                    return Err(fournisseur_refuse(&lieu, nom, n, "api", regle));
                }
                Some(hote) => api = Some((n, valeur, hote)),
                None => {
                    let regle = "l'URL d'une API s'écrit https://<hôte>[:<port>][/<chemin>], l'hôte en [A-Za-z0-9.-] \
                                 et le chemin en [A-Za-z0-9._~/-] : ni http, ni identifiants, ni requête";
                    return Err(fournisseur_refuse(&lieu, nom, n, "api", regle));
                }
            },
            "cle" if nom_de_variable(valeur) => variable = Some((n, valeur)),
            "cle" => {
                let regle = "cle est le nom d'une variable d'environnement, en [A-Z0-9_], jamais la clé elle-même";
                return Err(fournisseur_refuse(&lieu, nom, n, "cle", regle));
            }
            "api_relecteur" if valeur == "anthropic" => ligne_api_relecteur = n,
            "api_relecteur" => return refus("api_relecteur vaut anthropic"),
            "prix" => {
                let mut prix: Vec<(String, Prix)> = Vec::new();
                for element in &elements {
                    let Some((nom_prix, un_prix)) = prix_de(element).filter(|(m, _)| modele(m)) else {
                        return refus(&format!(
                            "un prix s'écrit <modèle> <entrée> <sortie> [<cache lu> [<cache écrit>]] : le modèle en \
                             {}, puis de deux à quatre décimaux positifs en dollars par million de jetons, six \
                             décimales au plus",
                            ecriture_du_modele(commande)
                        ));
                    };
                    if prix.iter().any(|(deja, _)| deja == nom_prix) {
                        return refus("un modèle n'a qu'un prix");
                    }
                    if commande && (un_prix.entree, un_prix.sortie) == (0, 0) {
                        return refus(
                            "under `sorte = commande`, a model has a price: with 0 for both its input and its output, \
                             `plafond` and the day's quota would count next to nothing",
                        );
                    }
                    prix.push((nom_prix.into(), un_prix));
                }
                (claude.prix, ligne_prix) = (prix, n);
            }
            "outils" if elements.iter().all(|outil| SORTANTS.contains(outil) || serveur_mcp(outil)) => {
                (claude.outils, ligne_outils) = (liste(), n);
            }
            "outils" => {
                return refus(&format!(
                    "un outil déclaré est mcp__<serveur> ou l'un de ceux-ci : {}",
                    SORTANTS.join(", ")
                ));
            }
            "mcp" if serveurs(valeur).is_some() => claude.mcp = Some(valeur.into()),
            "mcp" => {
                return refus(
                    "une configuration MCP est un objet JSON sur la ligne, sans clé redite, qui porte l'objet \
                     mcpServers",
                );
            }
            "mur" if commande && valeur != "natif" => {
                return refus("a hand of the kind `commande` runs only under `mur = natif`");
            }
            "mur" if valeur == "exige" => claude.mur = Mur::Exige,
            "mur" if valeur == "demande" => claude.mur = Mur::Demande,
            "mur" if valeur == "natif" => claude.mur = Mur::Natif,
            "mur" => return refus("le mur est exige, demande ou natif"),
            "reseau" if !elements.iter().all(domaine) => {
                return refus("un domaine s'écrit en [A-Za-z0-9.-], sans joker ni port");
            }
            // `lydite-reseau` refuserait de partir avec un tel nom (`normaliser_hote`, reseau/src/adresses.rs).
            "reseau" if elements.iter().any(|hote| hote.starts_with('.') || hote.contains("..")) => {
                return refus("a domain in `reseau` has no empty part: no dot at its start, no two dots in a row");
            }
            "reseau" if elements.iter().any(|hote| mene_a_la_machine(hote)) => {
                return refus(
                    "reseau ne nomme pas la machine elle-même (localhost, 127.x, 0.x) : une commande de la main y \
                     joindrait tout ce qui écoute",
                );
            }
            "reseau" => claude.reseau = liste(),
            "lecture" if !elements.iter().all(|chemin| lecture_permise(chemin)) => {
                return refus("une lecture est un chemin absolu ou en ~/…, sans .. ni joker (* ? [ ] { })");
            }
            // Lydite la lirait sous le dossier personnel, un autre lecteur peut-être à la racine du disque.
            "lecture" if elements.iter().any(|chemin| double_barre(chemin)) => {
                return refus("after `~/`, `lecture` gives a name, not another slash: write `~/x`, not `~//x`");
            }
            "lecture" => {
                (claude.lecture, claude.ligne_lecture) = (liste(), n);
            }
            "mesure" => match Mesure::lire(&elements) {
                Some(lue) => mesure = lue,
                None => {
                    return refus(
                        "mesure liste un ou deux réglages, chacun une fois : sans-lecture, sans-a1 (pour un banc de \
                         mesure seulement)",
                    );
                }
            },
            "proteges" => {
                for (i, chemin) in elements.iter().enumerate() {
                    let faute = hors_forme(chemin).map(String::from).or_else(|| {
                        chemin.chars().find(|c| "()*?[]{}\"\\".contains(*c)).map(|c| format!("porte « {c} »"))
                    });
                    if let Some(faute) = faute {
                        return refus(&format!(
                            "un chemin protégé est relatif à la racine du dépôt, en noms séparés par /, un / final \
                             pour un dossier, sans ( ) * ? [ ] {{ }} ni guillemet, hors de .git/ et de .claude/ : le \
                             chemin n° {} {faute}",
                            i + 1
                        ));
                    }
                }
                proteges = std::iter::once(LECONS.to_string()).chain(liste()).collect();
            }
            "plafond" => match centimes(valeur) {
                Some(centimes) => plafond = centimes,
                None => return refus("un plafond est un nombre positif de dollars, deux décimales au plus"),
            },
            _ => {
                // `delai_main` ou `delai_preuve` : des chiffres seuls, sans signe, et plus que zéro.
                let secondes = valeur.bytes().all(|c| c.is_ascii_digit()).then(|| valeur.parse::<u64>().ok());
                let Some(secondes) = secondes.flatten().filter(|secondes| *secondes > 0) else {
                    return refus("un délai est un entier positif de secondes");
                };
                let delai = if cle == "delai_main" { &mut delai_main } else { &mut delai_preuve };
                *delai = Duration::from_secs(secondes);
            }
        }
    }
    if claude.mcp.is_none() && claude.outils.iter().any(|outil| outil.starts_with("mcp__")) {
        let regle = "un serveur mcp__<serveur> ne se déclare qu'avec sa configuration, mcp";
        return Err(refusee(ligne_outils, Some("outils"), regle));
    }
    if commande {
        // Les clés que la sorte exige et que le texte ne donne pas, toutes d'un coup.
        let absentes: Vec<&(&str, &str)> = DE_COMMANDE.iter().filter(|(cle, _)| !vues.contains(cle)).collect();
        if !absentes.is_empty() {
            let cles: Vec<String> = absentes.iter().map(|(cle, _)| format!("`{cle}`")).collect();
            let lignes: Vec<String> = absentes.iter().map(|(_, ligne)| format!("`{ligne}`")).collect();
            return Err(Refus::new(
                Code::ProfilIncomplet,
                format!("{lieu} is of the kind `commande`, and does not give {}", cles.join(", ")),
                format!("Add {} to {lieu}, then accept the profile: lydite accept {nom}.", lignes.join(", ")),
            ));
        }
        // Rien de Claude Code ne revient : ce que le profil se tait sur un rôle, ce rôle prend `modele`.
        claude.decoupeur = claude.modele.clone();
        if !vues.contains(&"relance") {
            claude.relance = claude.modele.clone();
        }
        if !vues.contains(&"relecteur") {
            claude.relecteur = claude.modele.clone();
        }
        let nommes = [("modele", &claude.modele), ("relance", &claude.relance), ("relecteur", &claude.relecteur)];
        for (cle, modele) in nommes {
            if claude.prix.iter().all(|(nom_prix, _)| nom_prix != modele) {
                return Err(Refus::new(
                    Code::ProfilIncomplet,
                    format!("{lieu}:{ligne_prix}: `prix` has no price for {modele}, which `{cle}` names"),
                    format!(
                        "Add `{modele} <input> <output>`, in dollars per million tokens, to the line {ligne_prix} of \
                         {lieu}, then accept the profile: lydite accept {nom}."
                    ),
                ));
            }
        }
        if claude.reseau.iter().any(|hote| adresse(nom_d_hote(hote))) {
            return Err(refusee(
                ligne_reseau,
                Some("reseau"),
                "under `sorte = commande`, `reseau` gives host names, whose last part is not a number, not IP \
                 addresses: the network filter lets one written in full through without checking where it leads",
            ));
        }
        let hote_de_api = api.map(|(_, _, hote)| nom_d_hote(hote));
        if claude.reseau.iter().any(|hote| hote_de_api.is_some_and(|api| nom_d_hote(hote).eq_ignore_ascii_case(api))) {
            return Err(refusee(
                ligne_reseau,
                Some("reseau"),
                "the host of `api` does not go in `reseau`: the proof, which runs what the hand wrote, would reach \
                 the provider",
            ));
        }
    }
    // Un fournisseur se donne par `api` et `cle` ensemble : l'une seule est le refus 6027, sur sa ligne.
    let seule = |n: usize, cle: &str, manque: &str| {
        Refus::new(
            Code::Fournisseur,
            format!("{lieu}:{n} : « {cle} » est seule : un fournisseur se donne par api et cle ensemble"),
            format!(
                "Ajoute la ligne « {manque} » à {lieu}, ou retire la ligne {n}, puis accepte le profil : lydite \
                 accepter {nom}."
            ),
        )
    };
    claude.fournisseur = match (api, variable) {
        (None, None) => None,
        (Some((_, api, hote)), Some((_, cle))) => {
            Some(FournisseurDuProfil { api: api.into(), hote: hote.into(), cle: cle.into(), valeur: None })
        }
        (Some((n, ..)), None) => return Err(seule(n, "api", "cle = <NOM_DE_LA_VARIABLE>")),
        (None, Some((n, _))) => return Err(seule(n, "cle", "api = https://<hôte>/<chemin>")),
    };
    if !claude.prix.is_empty() && claude.fournisseur.is_none() {
        return Err(Refus::new(
            Code::Fournisseur,
            format!("{lieu}:{ligne_prix} : « prix » est seul : un prix se donne avec api"),
            format!(
                "Ajoute les lignes « api = https://<hôte>/<chemin> » et « cle = <NOM_DE_LA_VARIABLE> » à {lieu}, ou \
                 retire la ligne {ligne_prix}, puis accepte le profil : lydite accepter {nom}."
            ),
        ));
    }
    if ligne_api_relecteur != 0 && claude.fournisseur.is_none() {
        return Err(Refus::new(
            Code::Fournisseur,
            format!("{lieu}:{ligne_api_relecteur} : « api_relecteur » est seule : elle se donne avec api et cle"),
            format!(
                "Ajoute les lignes « api = https://<hôte>/<chemin> » et « cle = <NOM_DE_LA_VARIABLE> » à {lieu}, ou \
                 retire la ligne {ligne_api_relecteur}, puis accepte le profil : lydite accepter {nom}."
            ),
        ));
    }
    claude.relecteur_chez_anthropic = ligne_api_relecteur != 0;
    if !sorte {
        return Err(Refus::new(
            Code::ProfilIncomplet,
            format!("{lieu} ne dit pas sa sorte"),
            format!("Ajoute la ligne « sorte = claude » à {lieu}, puis accepte le profil : lydite accepter {nom}."),
        ));
    }
    // Les deux barrières qui gardent cette sorte hors de la voie de Claude Code, `mener` et une ligne de commande vide
    // ([`Profil::demande_avec`]), la reconnaissent à son conducteur, et non à la ligne `sorte`.
    assert_eq!(commande, claude.conducteur.is_some(), "a profile of the kind `commande` has a conductor");
    Ok(Profil { sorte: Sorte::Claude(Box::new(claude)), delai_main, delai_preuve, plafond, proteges, mesure })
}

/// Le chemin absolu en forme POSIX d'une règle de permission de Claude Code : `//` puis le chemin, `C:\x` donnant
/// `//c/x` sous Windows et `/x` donnant `//x` ailleurs. Pure : `windows` dit comment lire le chemin, pour que les tests
/// jouent les deux systèmes. Un chemin qu'une règle ne sait pas écrire, où elle tomberait seule et en silence, rend sa
/// raison, dont `borner` fait le refus 6023 : sous Windows, sans lettre de lecteur (UNC, `\\?\`) ; partout, relatif, ou
/// avec un nom qui porte une parenthèse, `*`, `?`, `[`, `]`, `{`, `}`, un guillemet ou une barre inverse.
pub(crate) fn regle_de_chemin(chemin: &str, windows: bool) -> Result<String, String> {
    let (mut regle, reste, separateurs): (String, &str, &[char]) = match (windows, chemin.as_bytes()) {
        (true, [lecteur, b':', b'\\' | b'/', ..]) if lecteur.is_ascii_alphabetic() => {
            (format!("//{}", char::from(lecteur.to_ascii_lowercase())), &chemin[3..], &['\\', '/'])
        }
        (false, [b'/', ..]) => ("/".into(), &chemin[1..], &['/']),
        (true, _) => return Err("sous Windows, il ne commence pas par une lettre de lecteur".into()),
        (false, _) => return Err("il n'est pas absolu".into()),
    };
    for nom in reste.split(separateurs).filter(|nom| !nom.is_empty()) {
        if let Some(c) = nom.chars().find(|c| "()*?[]{}\"\\".contains(*c)) {
            return Err(format!("le nom « {nom} » porte « {c} »"));
        }
        regle.push('/');
        regle.push_str(nom);
    }
    Ok(regle)
}

/// La règle de permission de ce chemin, que `quoi` nomme, sur le système qui joue : un chemin qui n'est pas de l'UTF-8,
/// ou qu'une règle ne sait pas écrire (voir [`regle_de_chemin`]), est le refus 6023, qui le nomme et dit `correction`.
fn en_regle(chemin: &Path, quoi: &str, correction: &str) -> Result<String, Refus> {
    let refus = |preuve: String| Refus::new(Code::DossierCheminRefuse, preuve, correction);
    let Some(texte) = chemin.to_str() else {
        return Err(refus(format!("{quoi} {} n'est pas de l'UTF-8", chemin.display())));
    };
    regle_de_chemin(texte, cfg!(windows)).map_err(|raison| refus(format!("{quoi} {texte} : {raison}")))
}

/// L'empreinte d'un texte : le SHA-256 de ses octets, BOM compris, en 64 hexadécimaux minuscules.
pub(crate) fn empreinte(texte: &str) -> String {
    hex(&sha256(texte.as_bytes()))
}

pub(crate) fn integre(nom: &str) -> Option<&'static str> {
    (nom == "claude").then_some(INTEGRE)
}

/// Le refus 6009 d'une ligne du profil : `<chemin>:<n>`, sa clé, et la règle de son cas. La ligne ne s'y recopie pas,
/// car elle peut porter un secret : la valeur (une clé dans `mcp`), ou le début même d'une ligne que Lydite ne
/// reconnaît pas (une clé collée seule). `cle` est donc un nom que le code écrit, jamais un texte lu dans le profil ;
/// `None` pour une ligne sans clé connue, que son numéro dit seul. De ce que la ligne porte, une règle ne dit que le
/// chemin en cause de `lecture`, dans un profil déjà accepté, et le signe fautif de `proteges`.
fn ligne_refusee(lieu: &str, nom: &str, n: usize, cle: Option<&'static str>, regle: &str) -> Refus {
    let cle = cle.map_or(String::new(), |cle| format!("« {cle} » : "));
    Refus::new(
        Code::ProfilLigneRefusee,
        format!("{lieu}:{n} : {cle}{regle}"),
        format!("Corrige la ligne {n} de {lieu}, puis accepte le profil : lydite accepter {nom}."),
    )
}

/// L'effort posé par le profil, ou ce que `lydite profil` dit sans clé.
fn effort_dit(effort: &Option<String>) -> &str {
    effort.as_deref().unwrap_or(EFFORT_PAR_DEFAUT)
}

/// Un programme sans dossier, que le système cherche.
fn nom_nu(programme: &str) -> bool {
    let mut composants = Path::new(programme).components();
    matches!((composants.next(), composants.next()), (Some(Component::Normal(_)), None))
}

/// Les noms des serveurs d'une configuration MCP : les clés de son objet `mcpServers`, triées. `None` si ce n'est pas
/// un objet JSON qui porte l'objet `mcpServers`, ou si une clé s'y redit à quelque niveau que ce soit : `lire` refuse
/// alors la ligne `mcp`, et la déclaration d'une main a toujours ses noms.
fn serveurs(mcp: &str) -> Option<Vec<String>> {
    let Ok(Json::Objet(racine)) = json::document(mcp) else { return None };
    let Some(Json::Objet(serveurs)) = racine.get("mcpServers") else { return None };
    Some(serveurs.keys().cloned().collect())
}

/// Un `mcp__<serveur>`, le serveur en `[A-Za-z0-9_-]`.
fn serveur_mcp(outil: &str) -> bool {
    let serveur = outil.strip_prefix("mcp__");
    serveur.is_some_and(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c)))
}

/// L'hôte d'une URL d'API, port compris, si elle s'écrit `https://<hôte>[:<port>][/<chemin>]` : l'hôte en
/// `[A-Za-z0-9.-]`, le port en un à cinq chiffres, le chemin en `[A-Za-z0-9._~/-]`. Ni `http`, ni identifiants, ni
/// requête, ni fragment : aucune clé ne se glisse dans une URL, et l'hôte, que le fil note, est de l'ASCII sans
/// blanc.
fn hote_de(api: &str) -> Option<&str> {
    let reste = api.strip_prefix("https://")?;
    let (hote, chemin) = reste.split_once('/').unwrap_or((reste, ""));
    let (nom, port) = hote.split_once(':').map_or((hote, None), |(nom, port)| (nom, Some(port)));
    let nom_permis = !nom.is_empty() && nom.bytes().all(|c| c.is_ascii_alphanumeric() || b".-".contains(&c));
    let port_permis = port.is_none_or(|port| (1..=5).contains(&port.len()) && port.bytes().all(|c| c.is_ascii_digit()));
    let chemin_permis = chemin.bytes().all(|c| c.is_ascii_alphanumeric() || b"._~/-".contains(&c));
    (nom_permis && port_permis && chemin_permis).then_some(hote)
}

/// Un nom de modèle : en `[a-z0-9.-]` pour Claude Code (un alias ou un nom complet), et, quand `large` (la sorte
/// `commande`), en `[A-Za-z0-9._:/-]`, comme son fournisseur le donne. Le `-` de tête se juge à part : chaque valeur
/// du profil le refuse, et `plan::modele_permis` le refuse aussi.
pub(crate) fn nom_de_modele(nom: &str, large: bool) -> bool {
    let petit = |c: u8| c.is_ascii_lowercase() || c.is_ascii_digit() || b".-".contains(&c);
    let large_en_plus = |c: u8| c.is_ascii_uppercase() || b"_:/".contains(&c);
    nom.bytes().all(|c| petit(c) || (large && large_en_plus(c)))
}

/// L'écriture que [`nom_de_modele`] permet, telle qu'un refus la dit.
pub(crate) fn ecriture_du_modele(large: bool) -> &'static str {
    if large { "[A-Za-z0-9._:/-]" } else { "[a-z0-9.-]" }
}

/// L'hôte d'une URL sans son port, puis sans le point final de la racine : le nom que deux hôtes se comparent.
fn nom_d_hote(hote: &str) -> &str {
    let sans_port = hote.split_once(':').map_or(hote, |(nom, _)| nom);
    sans_port.strip_suffix('.').unwrap_or(sans_port)
}

/// Vrai si `hote`, sans son port ni point final, est une adresse IPv4 sous une forme que lirait un résolveur : en
/// entier, courte (`127.1`), en un seul nombre, en octal ou en hexadécimal (`0x7f000001`). Son dernier mot est alors un
/// nombre, ce que n'est celui d'aucun nom public ; un nom privé qui finirait ainsi (`gpu.1`) est refusé avec elles.
fn adresse(hote: &str) -> bool {
    let dernier = hote.rsplit('.').next().unwrap_or(hote).to_ascii_lowercase();
    match dernier.strip_prefix("0x") {
        Some(chiffres) => chiffres.bytes().all(|c| c.is_ascii_hexdigit()),
        None => dernier.bytes().all(|c| c.is_ascii_digit()),
    }
}

/// L'adresse IPv4 que `hote` écrit en entier, lue par la bibliothèque standard, un point final toléré :
/// `0.pool.exemple.test` est un nom, pas une adresse.
fn adresse_ecrite(hote: &str) -> Option<Ipv4Addr> {
    hote.strip_suffix('.').unwrap_or(hote).parse().ok()
}

/// Vrai si `hote` mène à la machine elle-même : `localhost`, un nom en `.localhost`, ou une adresse écrite dont le
/// premier nombre est 127 ou 0. Ni la casse ni un point final ne comptent.
// raccourci : une autre adresse de la machine, ou un nom qui y mène, passe, car Lydite ne lit pas ses interfaces ni ne
// résout les noms ; monter (les lire) si un profil doit s'en garder
fn mene_a_la_machine(hote: &str) -> bool {
    let hote = hote.to_ascii_lowercase();
    let nom = hote.strip_suffix('.').unwrap_or(&hote);
    nom == "localhost"
        || nom.ends_with(".localhost")
        || adresse_ecrite(nom).is_some_and(|adresse| matches!(adresse.octets()[0], 127 | 0))
}

/// Le prix d'un modèle chez un fournisseur, en micro-dollars par million de jetons. La réflexion n'a pas de prix à
/// elle : la sortie la contient déjà.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Prix {
    pub(crate) entree: u64,
    pub(crate) sortie: u64,
    pub(crate) cache_lu: u64,
    pub(crate) cache_ecrit: u64,
}

/// Un élément de `prix` : le modèle, puis ses [`Prix`]. Un cache sans prix se compte au prix d'entrée.
fn prix_de(element: &str) -> Option<(&str, Prix)> {
    let mut mots = element.split_whitespace();
    let modele = mots.next()?;
    let entree = micro_dollars(mots.next()?)?;
    let sortie = micro_dollars(mots.next()?)?;
    let cache_lu = mots.next().map(micro_dollars).unwrap_or(Some(entree))?;
    let cache_ecrit = mots.next().map(micro_dollars).unwrap_or(Some(entree))?;
    mots.next().is_none().then_some((modele, Prix { entree, sortie, cache_lu, cache_ecrit }))
}

/// Un plafond : un décimal strictement positif, sans signe ni exposant, deux décimales au plus, en centimes.
pub(crate) fn centimes(nombre: &str) -> Option<u64> {
    let (entier, fraction) = nombre.split_once('.').unwrap_or((nombre, ""));
    let chiffres = |s: &str| s.bytes().all(|c| c.is_ascii_digit());
    let permis = !entier.is_empty() && chiffres(entier) && chiffres(fraction) && fraction.len() <= 2;
    if !permis || (nombre.contains('.') && fraction.is_empty()) {
        return None;
    }
    let fraction: u64 = format!("{fraction:0<2}").parse().ok()?;
    let total = entier.parse::<u64>().ok()?.checked_mul(100)?.checked_add(fraction)?;
    (total > 0).then_some(total)
}

/// Un décimal positif ou nul, sans signe ni exposant, six décimales au plus, en millionièmes.
fn micro_dollars(nombre: &str) -> Option<u64> {
    let (entier, fraction) = nombre.split_once('.').unwrap_or((nombre, ""));
    let chiffres = |s: &str| s.bytes().all(|c| c.is_ascii_digit());
    let permis = !entier.is_empty() && chiffres(entier) && chiffres(fraction) && fraction.len() <= 6;
    if !permis || (nombre.contains('.') && fraction.is_empty()) {
        return None;
    }
    let entier: u64 = entier.parse().ok()?;
    let fraction: u64 = format!("{fraction:0<6}").parse().ok()?;
    entier.checked_mul(1_000_000)?.checked_add(fraction)
}

/// Le nom d'une variable d'environnement, en `[A-Z0-9_]`, non vide.
fn nom_de_variable(nom: &str) -> bool {
    !nom.is_empty() && nom.bytes().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
}

/// Le refus 6027 d'une ligne du fournisseur : `<chemin>:<n> : « <clé> » : <règle>`. Il ne reprend pas la valeur de
/// la ligne : une clé collée dans `cle`, ou des identifiants dans `api`, ne s'écrivent pas sur stderr.
fn fournisseur_refuse(lieu: &str, nom: &str, n: usize, cle: &str, regle: &str) -> Refus {
    Refus::new(
        Code::Fournisseur,
        format!("{lieu}:{n} : « {cle} » : {regle}"),
        format!("Corrige la ligne {n} de {lieu}, puis accepte le profil : lydite accepter {nom}."),
    )
}

/// Une entrée de `lecture` : un chemin absolu ou en `~/…`, sans `..` ni joker.
fn lecture_permise(chemin: &str) -> bool {
    (chemin.starts_with("~/") || Path::new(chemin).is_absolute())
        && !Path::new(chemin).components().any(|composant| composant == Component::ParentDir)
        && !chemin.contains(JOKERS)
}

/// Une entrée de `lecture` qui, après `~/`, a une barre de plus avant tout nom : `~//x`, et `~/.//x` ou `~/ /x`, qu'un
/// lecteur qui en ôterait le point ou le blanc lirait de même.
fn double_barre(chemin: &str) -> bool {
    let premier = chemin.strip_prefix("~/").and_then(|reste| reste.split_once(std::path::is_separator));
    premier.is_some_and(|(nom, _)| matches!(nom.trim(), "" | "." | ".."))
}

/// Ce chemin, sa casse ôtée : deux chemins qu'un système de fichiers qui ignore la casse tient pour un seul y sont
/// égaux. Lydite les compare ainsi sur tout système, car rien ici ne dit celui d'un dossier. Minuscules puis
/// majuscules : certaines lettres (`ſ`, le `K` du kelvin) ne rejoignent les leurs que par l'une ou par l'autre.
// raccourci : deux écritures d'un même accent (NFC, NFD), qu'APFS confond, restent deux noms, et de même un nom où se
// cache un signe invisible, que des systèmes sans casse ignorent ; monter si Lydite tourne sur un tel système
pub(crate) fn sans_casse(chemin: &Path) -> PathBuf {
    PathBuf::from(chemin.to_string_lossy().to_lowercase().to_uppercase())
}

/// Le chemin qu'une entrée de `lecture` nomme : `~/…` déplié sous `personnel`, ou l'entrée telle quelle, dans les deux
/// cas sans barre ni `/.` à sa fin : le système ne trouverait pas de fichier à `auth.json/`, et le mur natif, qui ôte
/// cette fin sous `~/`, l'ouvrirait. `None` si elle mène par `~/` à un dossier personnel qu'on ne connaît pas.
fn chemin_de_lecture(entree: &str, personnel: Option<&Path>) -> Option<PathBuf> {
    let chemin = match entree.strip_prefix("~/") {
        Some(reste) => personnel?.join(reste),
        None => PathBuf::from(entree),
    };
    Some(chemin.components().collect())
}

/// Les morceaux de la preuve que Kraken prête à la main : la commande coupée sur ` && `. Chaque morceau donne
/// `Bash(<morceau>)` et `PowerShell(<morceau>)` (`Bash(...)` vaut aussi pour Monitor), et sort du bac à sable de Claude
/// Code sous un mur demandé (voir `demande`). Un morceau blanc, ou qui sort de `[A-Za-z0-9 ._/=-]`, prêterait plus que
/// lui-même (un joker, un `:*`, une parenthèse qui ferme la règle, un enchaînement, une redirection, une expansion) :
/// alors rien n'est prêté, `None`. Sous le mur, les commandes passent sans invite ; le prêt sert la main sans mur.
fn pret(verifier: &str) -> Option<Vec<&str>> {
    let morceaux: Vec<&str> = verifier.split(" && ").collect();
    let permis = |c: u8| c.is_ascii_alphanumeric() || b" ._/=-".contains(&c);
    if morceaux.iter().any(|morceau| morceau.trim().is_empty() || !morceau.bytes().all(permis)) {
        return None;
    }
    Some(morceaux)
}

/// Un tableau JSON compact de chaînes, chacune écrite par `json::chaine`.
fn tableau(chaines: impl IntoIterator<Item = String>) -> String {
    format!("[{}]", chaines.into_iter().map(|chaine| json::chaine(&chaine)).collect::<Vec<_>>().join(","))
}

#[cfg(test)]
mod tests;
