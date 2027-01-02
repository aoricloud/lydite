//! La seule liste des formes de clés de Lydite : [`forme_de_cle`] rend le nom de la première forme que porte une ligne.
//! Le relevé des points à justifier et le refus de publication (8005) la lisent, et aucun des deux n'a sa propre liste.
//!
//! À part, une clé dont Lydite connaît la valeur, celle du fournisseur d'une main de la sorte `commande` : ses traces
//! ([`traces_de`]) se cherchent telles quelles ([`porte_une_trace`]) dans ce que cette main laisse (7023). Ce que
//! Lydite coupe avant de les chercher ne les partage pas ([`queue_sans_couper`]), et ce qu'il montre sans les chercher
//! les masque ([`masquer`]).

use crate::coeur::erreur::{Refus, queue};

/// Le début d'un en-tête PEM : cinq tirets, `BEGIN`, un blanc.
const DEBUT_PEM: &str = "-----BEGIN ";
/// La fin d'un en-tête de clé privée PEM : les mots qui la disent, puis cinq tirets.
const FIN_PEM: &str = "PRIVATE KEY-----";

/// `octets[i]` est au début de la ligne ou après un caractère qui n'est ni une lettre ASCII, ni un chiffre, ni `_`.
fn a_sa_frontiere(octets: &[u8], i: usize) -> bool {
    i == 0 || !(octets[i - 1].is_ascii_alphanumeric() || octets[i - 1] == b'_')
}

/// `texte` porte `prefixe` à une frontière, suivi d'au moins `longueur` caractères que `permis` accepte : une
/// occurrence suffit, la première n'empêche pas les suivantes.
fn porte_un_prefixe(texte: &str, prefixe: &str, permis: impl Fn(u8) -> bool, longueur: usize) -> bool {
    let octets = texte.as_bytes();
    texte.match_indices(prefixe).any(|(i, _)| {
        a_sa_frontiere(octets, i) && octets[i + prefixe.len()..].iter().take_while(|c| permis(**c)).count() >= longueur
    })
}

/// `texte` porte, à une frontière, `AKIA` ou `ASIA` suivi d'exactement 16 majuscules ou chiffres ASCII, puis de la
/// fin de la ligne ou d'un caractère qui n'est ni une lettre ASCII ni un chiffre.
fn porte_un_identifiant_aws(texte: &str) -> bool {
    let octets = texte.as_bytes();
    ["AKIA", "ASIA"].iter().any(|prefixe| {
        texte.match_indices(prefixe).any(|(i, _)| {
            let corps = &octets[i + prefixe.len()..];
            let seize = corps.len() >= 16 && corps[..16].iter().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
            seize && a_sa_frontiere(octets, i) && !corps.get(16).is_some_and(|c| c.is_ascii_alphanumeric())
        })
    })
}

/// Le nom montré de la première forme de clé de la liste que porte la ligne ajoutée `texte`, s'il y en a une.
// raccourci : une forme hors de la liste (Slack, Stripe, Google, un jeton JWT, un mot de passe, une valeur longue après
// `api_key =`, un bloc de clé privée PGP dont l'en-tête ne finit pas par les mots de la forme PEM suivis de cinq
// tirets) n'est pas vue, monter si un fournisseur dont le code tient les clés manque à la liste
// raccourci : une clé coupée sur deux lignes ou encodée (base64, hexadécimal) n'est pas vue, monter si une main en
// écrit ainsi
// raccourci : une fausse clé d'essai ou un exemple de documentation qui ont la forme sont relevés et refusés, c'est
// voulu : Lydite ne juge pas
pub(crate) fn forme_de_cle(texte: &str) -> Option<&'static str> {
    let cle = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c == b'-';
    let alphanumerique = |c: u8| c.is_ascii_alphanumeric();
    if porte_un_prefixe(texte, "sk-ant-", cle, 20) {
        return Some("Anthropic key");
    }
    if porte_un_prefixe(texte, "sk-", cle, 30) {
        return Some("sk- key");
    }
    let jeton = ["ghp_", "gho_", "ghu_", "ghs_", "ghr_"].iter().any(|p| porte_un_prefixe(texte, p, alphanumerique, 30));
    if jeton || porte_un_prefixe(texte, "github_pat_", |c| alphanumerique(c) || c == b'_', 30) {
        return Some("GitHub token");
    }
    if porte_un_identifiant_aws(texte) {
        return Some("AWS access key ID");
    }
    if porte_un_prefixe(texte, "K00", |c| alphanumerique(c) || c == b'/' || c == b'+', 20) {
        return Some("Backblaze key");
    }
    if porte_un_prefixe(texte, "cio", alphanumerique, 32) {
        return Some("crates.io token");
    }
    let pem = texte.find(DEBUT_PEM).is_some_and(|i| texte[i + DEBUT_PEM.len()..].contains(FIN_PEM));
    pem.then_some("PEM private key")
}

/// Ce qui trahit la clé `cle` dans un texte : ses seize derniers signes, ou elle entière si elle est plus courte, sans
/// les blancs de ses bords (d'une sortie coupée ailleurs, la fin reste : une clé dont la coupe laisse ces seize signes
/// se voit encore), et sans le blanc qui ouvrirait ces seize-là, qu'un texte dont on ôte les blancs perdrait, s'il en
/// reste douze signes ; et, à plus de douze signes, la forme masquée que Hermes Agent en écrit dans la copie d'une
/// demande ratée (1.0.8, `agent/api_error_summary.py`), ses huit premiers signes, `...`, ses quatre derniers. Les huit
/// premiers seuls n'en sont pas une : un fournisseur ouvre souvent toutes ses clés de même (`sk-or-v1-`), et un travail
/// honnête peut parler de ce préfixe. D'une clé de douze signes, Hermes ne montre rien. Rien ne se cherche d'une valeur
/// plus courte : ce n'est pas une clé, mais le mot posé pour un fournisseur qui n'en demande pas (`none`), qu'un
/// travail honnête écrit. Chacune en UTF-8 et en UTF-16 : git garde en UTF-8 un fichier UTF-16 sous l'attribut
/// `working-tree-encoding`.
// raccourci : une clé coupée, encodée ou masquée autrement n'est pas vue, comme ce que Hermes laisse d'une clé qu'il
// caviarde dans un texte (six premiers signes, ou quatre) ; monter si ce reste doit refuser aussi
pub(crate) fn traces_de(cle: &str) -> Vec<Vec<u8>> {
    textes_de(cle).iter().flat_map(|texte| encodages_de(texte)).collect()
}

/// La fin de la clé, la première de ses [`traces_de`], dans chaque encodage : ce qui se cherche dans un texte que
/// Lydite jette. Sa forme masquée n'y dit rien à révoquer, et ne se montre pas.
pub(crate) fn fins_de(cle: &str) -> Vec<Vec<u8>> {
    textes_de(cle).first().map_or_else(Vec::new, |fin| encodages_de(fin).into())
}

/// Où la clé du fournisseur s'est montrée pendant qu'une main, ou une commande rejouée pour elle, tournait. À part des
/// textes que Lydite en garde, et cherche lui-même : il en jette, et la clé qui s'y montre est à révoquer aussi.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct CleVue {
    /// Dans ce qu'elle a écrit ([`fins_de`]).
    pub(crate) dite: bool,
    /// Dans le nom d'un hôte qu'elle a demandé au filtre réseau.
    pub(crate) hote: bool,
}

impl CleVue {
    /// L'une ou l'autre.
    pub(crate) fn ou(self, autre: CleVue) -> CleVue {
        CleVue { dite: self.dite || autre.dite, hote: self.hote || autre.hote }
    }
}

/// Les textes que [`traces_de`] encode : la fin de la clé, puis sa forme masquée.
fn textes_de(cle: &str) -> Vec<String> {
    let signes: Vec<char> = cle.trim().chars().collect();
    if signes.len() < 12 {
        return Vec::new();
    }
    let bout = |signes: &[char]| signes.iter().collect::<String>();
    let fin = bout(&signes[signes.len().saturating_sub(16)..]);
    // Cherchée sans ce blanc, elle se trouve aussi avec lui.
    let nue = fin.trim_start();
    let mut textes = vec![if nue.chars().count() < 12 { fin.clone() } else { nue.to_string() }];
    if signes.len() > 12 {
        textes.push(format!("{}...{}", bout(&signes[..8]), bout(&signes[signes.len() - 4..])));
    }
    textes
}

/// `texte` en UTF-16, dans les deux ordres d'octets, puis en UTF-8.
fn encodages_de(texte: &str) -> [Vec<u8>; 3] {
    let seize = |octets: fn(u16) -> [u8; 2]| texte.encode_utf16().flat_map(octets).collect();
    [seize(u16::to_le_bytes), seize(u16::to_be_bytes), texte.as_bytes().to_vec()]
}

/// `texte` tel que Rust le cite (`{:?}`), puis tel que git cite un nom de fichier : un guillemet, une barre inverse, et
/// pour git tout octet hors de l'ASCII, s'y échappent ; une tabulation et ses pareilles aussi, par leur lettre.
fn citations_de(texte: &str) -> [String; 2] {
    let rust = format!("{texte:?}");
    let de_git = |octet: u8| match octet {
        b'"' | b'\\' => format!("\\{}", char::from(octet)),
        b' '..=b'~' => char::from(octet).to_string(),
        7..=13 => format!("\\{}", char::from(b"abtnvfr"[usize::from(octet - 7)])),
        _ => format!("\\{octet:03o}"),
    };
    [rust[1..rust.len() - 1].to_string(), texte.bytes().map(de_git).collect()]
}

/// `octets` porte une de ces `traces`, telle quelle ; aucune n'est vide.
pub(crate) fn porte_une_trace(octets: &[u8], traces: &[Vec<u8>]) -> bool {
    // Le premier octet d'abord : huit fois plus vite, et la vague attend cette recherche.
    traces.iter().any(|trace| octets.windows(trace.len()).any(|fenetre| fenetre[0] == trace[0] && fenetre == trace))
}

/// Ce qui, dans un texte, ne se coupe pas en deux et ne se montre pas : `cle` entière, sans les blancs de ses bords, et
/// chacune de ses traces ([`traces_de`]), dans chacun de leurs encodages quand il s'y écrit, et telles que Rust ou git
/// les citent ; puis de même la clé en minuscules, comme un client écrit l'hôte qu'il demande. Rien d'une valeur trop
/// courte pour avoir des traces.
fn ecritures_de(cle: &str) -> Vec<String> {
    let minuscule = cle.to_lowercase();
    let formes = [cle, &minuscule];
    let formes = if minuscule == cle { &formes[..1] } else { &formes[..] };
    let textes: Vec<String> = formes.iter().flat_map(|forme| textes_de(forme)).collect();
    let entieres = formes.iter().map(|forme| forme.trim().to_string()).filter(|_| !textes.is_empty());
    let ecrit = |texte: String| {
        let encodees = encodages_de(&texte).into_iter().filter_map(|ecriture| String::from_utf8(ecriture).ok());
        encodees.chain(citations_de(&texte))
    };
    entieres.chain(textes.iter().cloned()).flat_map(ecrit).collect()
}

/// Où couper `octets`, à `coupe` ou avant : si une écriture de `cle` ([`ecritures_de`]) est à cheval dessus, la coupe
/// recule à son début, car ce qui en resterait ne se reconnaîtrait plus.
pub(crate) fn coupe_hors_de(octets: &[u8], coupe: usize, cle: &str) -> usize {
    let debut_de = |ecriture: &String| {
        (coupe.saturating_sub(ecriture.len() - 1)..coupe)
            .find(|&debut| octets[debut..].starts_with(ecriture.as_bytes()))
    };
    ecritures_de(cle).iter().filter_map(debut_de).min().unwrap_or(coupe)
}

/// [`queue`], sans partager `cle` ([`coupe_hors_de`]) : la fin gardée la porte alors entière, et elle s'y cherche
/// encore.
pub(crate) fn queue_sans_couper(texte: &str, cle: &str) -> String {
    texte[coupe_hors_de(texte.as_bytes(), texte.len() - queue(texte).len(), cle)..].to_string()
}

/// `texte`, où `[key]` tient la place de chaque écriture de `cle` ([`ecritures_de`]), sous toute casse de ses lettres
/// ASCII, et de celles qui se chevauchent.
pub(crate) fn masquer(texte: &str, cle: &str) -> String {
    let mut ecrites: Vec<(usize, usize)> = Vec::new();
    for ecriture in ecritures_de(cle) {
        let ici = |debut: &usize| {
            let vu = texte.as_bytes().get(*debut..*debut + ecriture.len());
            vu.is_some_and(|vu| vu.eq_ignore_ascii_case(ecriture.as_bytes()))
        };
        ecrites.extend((0..texte.len()).filter(ici).map(|debut| (debut, debut + ecriture.len())));
    }
    ecrites.sort_unstable();
    let (mut masque, mut suite) = (String::new(), 0);
    for (debut, fin) in ecrites {
        if debut >= suite {
            masque.push_str(&texte[suite..debut]);
            masque.push_str("[key]");
        }
        suite = suite.max(fin);
    }
    masque + &texte[suite..]
}

/// `ligne` du journal d'un filtre réseau, où `[key]` tient la place de chaque mot qui porte une de ces `traces` : le
/// nom d'hôte entier ; `None` si aucun n'en porte. Le filtre écrit les noms en minuscules, où la casse de la clé se
/// perd : ses traces sont donc celles de la clé en minuscules.
pub(crate) fn sans_ces_mots(ligne: &[u8], traces: &[Vec<u8>]) -> Option<Vec<u8>> {
    let porte = |mot: &[u8]| porte_une_trace(&mot.to_ascii_lowercase(), traces);
    let mots = ligne.split(|octet| *octet == b' ').map(|mot| if porte(mot) { &b"[key]"[..] } else { mot });
    porte(ligne).then(|| mots.collect::<Vec<_>>().join(&b' '))
}

/// `refus`, dont la preuve ne montre plus `cle` ([`masquer`]) : elle cite ce que git dit, des noms de fichiers.
pub(crate) fn masquer_le_refus(refus: Refus, cle: &str) -> Refus {
    Refus { preuve: masquer(&refus.preuve, cle), ..refus }
}
