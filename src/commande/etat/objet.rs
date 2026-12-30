//! `lydite status --json` et `lydite wait --json` : tout le fil en un objet JSON sur une ligne, pour un programme.
//!
//! Il dit chaque vague, et non la seule dernière, d'après le rejeu ([`crate::coeur::fil::etat`]) : l'état d'une main
//! vient de [`etat_de_main`], celui que le texte rend aussi. Ce qu'il promet à un programme est dans
//! `docs/status-json.md`.

use super::{EtatDeMain, assemblees_de, etat_de_main};
use crate::coeur::fil::Vague;
use crate::coeur::fil::{
    Base, Couleur, Evenement, Foi, Issue, Jouee, LancementLu, LancementVague, Main, Mur, PreuveVague, Role, Tentative,
};
use crate::coeur::json::{chaine_visible as texte, objet};
use crate::coeur::plan::Rouge;
use crate::coeur::protocole::Jetons;

/// La version de la forme : elle monte si une clé change de nom, de type ou de sens, ou disparaît. Une clé ou un mot
/// neuf ne la change pas.
const SCHEMA: u64 = 1;

/// L'objet entier. `lancements` sont les `vague.lancement`, `vague.fin`, `vague.preuve` et `vague.seuil` du fil ;
/// `court` dit si le dernier lancement, qui n'a pas écrit sa fin, tient encore le dossier ; `tenu` dit si un lancement
/// tient le dossier (la clé `running`, que `wait` dit fausse), ouvert ou non.
pub(super) fn dire(
    vagues: &[Vague],
    lancements: &[LancementLu],
    (sceaux, ecarts): (usize, usize),
    maintenant: &str,
    court: bool,
    tenu: bool,
) -> String {
    let ouverture = |id: &str| {
        lancements.iter().find_map(|lu| match lu {
            LancementLu::Ouvert(ouvert) if ouvert.vague == id => Some(ouvert),
            _ => None,
        })
    };
    let fin = |id: &str| {
        lancements.iter().find_map(|lu| match lu {
            LancementLu::Sorti(sortie) if sortie.vague == id => Some(sortie.code),
            _ => None,
        })
    };
    let plafond = |id: &str| {
        let seuil = lancements.iter().find_map(|lu| match lu {
            LancementLu::Seuil(seuil) if seuil.vague == id => Some(seuil),
            _ => None,
        });
        ou_nul(seuil, |seuil| {
            objet(&[
                ("micro_dollars", seuil.plafond.to_string()),
                ("review_reserve_micro_dollars", seuil.reserve.to_string()),
            ])
        })
    };
    let preuves = |id: &str| {
        let preuve = |lu: &LancementLu| match lu {
            LancementLu::Preuve(preuve) if preuve.vague == id => Some(dire_la_preuve(preuve)),
            _ => None,
        };
        liste(lancements.iter().filter_map(preuve))
    };
    let mut groupes: Vec<Vec<&Vague>> = Vec::new();
    for vague in vagues {
        let suite = groupes
            .last()
            .and_then(|groupe| groupe.last())
            .is_some_and(|avant| fin(&avant.id).is_none() && suit(&avant.id, &vague.id, ouverture(&vague.id)));
        match groupes.last_mut() {
            Some(groupe) if suite => groupe.push(vague),
            _ => groupes.push(vec![vague]),
        }
    }
    let nombre = groupes.len();
    let dits = groupes.iter().enumerate().map(|(rang, groupe)| {
        let (premiere, derniere) = (groupe[0], groupe[groupe.len() - 1]);
        let (ouvert, sortie) = (ouverture(&premiere.id), fin(&derniere.id));
        let etat = match (sortie, ouverture(&derniere.id)) {
            (Some(_), _) => "ended",
            (None, Some(_)) if court && rang + 1 == nombre => "running",
            (None, Some(_)) => "interrupted",
            (None, None) => "unknown",
        };
        let mains = groupe.iter().flat_map(|vague| vague.mains.values());
        let dites = groupe.iter().enumerate().map(|(place, vague)| {
            let (genre, de) = genre(vague, place, groupe);
            dire_la_vague(vague, (genre, de), preuves(&vague.id), maintenant, etat == "interrupted")
        });
        objet(&[
            ("id", texte(&premiere.id)),
            ("state", texte(etat)),
            ("exit", ou_nul(sortie, |code| code.to_string())),
            ("version", ou_nul(ouvert, |ouvert| texte(&ouvert.version))),
            ("plan", ou_nul(ouvert.and_then(|ouvert| ouvert.plan.as_ref()), |plan| texte(plan))),
            ("repository", dite(premiere, &premiere.depot)),
            ("opened", non_vide(&premiere.instants.0)),
            ("updated", non_vide(groupe.iter().map(|vague| vague.instants.1.as_str()).max().unwrap_or_default())),
            ("ceiling", plafond(&premiere.id)),
            ("cost", cout(mains.flat_map(|main| main.tentatives.values()))),
            ("waves", liste(dites)),
        ])
    });
    objet(&[
        ("schema", SCHEMA.to_string()),
        ("read_at", texte(maintenant)),
        ("seals", sceaux.to_string()),
        ("faults", ecarts.to_string()),
        ("running", tenu.to_string()),
        ("launches", liste(dits)),
    ])
}

/// La vague `id` suit-elle `avant`, la vague juste avant elle au fil, dans le même lancement ? Un seul lancement tient
/// le dossier à la fois, donc les vagues d'un lancement se suivent au fil. Leurs ids (`<ms>_<processus>_<tirage>`, voir
/// `fil::lot`) ont le même processus et un tirage qui croît, et seule la première vague d'un `--plan` a l'empreinte de
/// son plan à son `vague.lancement` (`ouverte`). L'appelant regarde de plus que `avant` n'a pas la fin de son
/// lancement. Un id d'une autre forme ouvre un lancement à lui.
// raccourci : un numéro de processus repris par le lancement qui suit un lancement mort sans sa fin, sans `--plan` et à
// un tirage plus grand, le ferait prendre pour sa suite ; deux lancements entremêlés, d'avant le verrou (0.3.0), se
// coupent ; monter vers un id de lancement au fil si le cas se montre
fn suit(avant: &str, id: &str, ouverte: Option<&LancementVague>) -> bool {
    let coupe = |id: &str| {
        let (reste, tirage) = id.rsplit_once('_')?;
        let (_, processus) = reste.split_once('_')?;
        Some((processus.parse::<u64>().ok()?, tirage.parse::<u64>().ok()?))
    };
    let (Some(a), Some(b)) = (coupe(avant), coupe(id)) else { return false };
    a.0 == b.0 && a.1 < b.1 && ouverte.is_none_or(|ouverte| ouverte.plan.is_none())
}

/// Le genre d'une vague, et la vague dont elle est la suite, d'après ses liens et sa place dans son lancement.
fn genre<'a>(vague: &'a Vague, place: usize, groupe: &[&'a Vague]) -> (&'static str, Option<&'a str>) {
    let relue = vague.relecture.as_ref().map(|relecture| &relecture.relue).or(vague.relit.as_ref());
    if let Some(corrigee) = &vague.corrige {
        ("correction", Some(corrigee))
    } else if let Some(relue) = relue {
        ("review", Some(relue))
    } else if vague.assemblage.is_none() {
        let decoupeur = vague.plan_pris.is_some() || vague.role == Some(Role::Decoupeur);
        (if decoupeur { "split" } else { "copies" }, None)
    } else if place == 0 || vague.decoupage.is_some() {
        ("plan", vague.decoupage.as_deref())
    } else {
        ("ci_retry", groupe.iter().find(|vague| vague.assemblage.is_some()).map(|vague| vague.id.as_str()))
    }
}

// raccourci : une rangée par main, jusqu'à `NOMBRE_MAX` par vague : un fil écrit exprès, de cent vagues de 10 000 mains
// en 23 Ko, donne 272 Mo ; monter (borner les mains que le fil ne nomme pas) si un fil ne vient plus du seul compte
fn dire_la_vague(
    vague: &Vague,
    (genre, de): (&str, Option<&str>),
    preuves: String,
    maintenant: &str,
    interrompue: bool,
) -> String {
    let assemblees = assemblees_de(vague);
    let plus_grande = vague.mains.last_key_value().map_or(0, |(n, _)| *n);
    let mains = (1..=vague.n.max(plus_grande)).map(|k| {
        let etat = etat_de_main(vague.mains.get(&k), assemblees.as_ref(), maintenant, interrompue);
        dire_la_main(vague, k, etat)
    });
    let forge = vague.forge.as_ref();
    let pr = forge.and_then(|forge| forge.pr.as_ref().map(|pr| (pr, forge.ci)));
    objet(&[
        ("id", texte(&vague.id)),
        ("kind", texte(genre)),
        ("of", ou_nul(de, texte)),
        ("opened", non_vide(&vague.instants.0)),
        ("objective", dite(vague, &vague.objectif)),
        ("branch", ou_nul(vague.assemblage.as_ref(), |(branche, _)| texte(branche))),
        ("proof", ou_nul(vague.assemblage.as_ref().map(|(_, p)| p).or(vague.verifier.as_ref()), |p| texte(p))),
        ("proof_runs", preuves),
        (
            "review",
            ou_nul(vague.relecture.as_ref(), |rendue| {
                objet(&[("remarks", rendue.n.to_string()), ("blocking", rendue.bloquantes.to_string())])
            }),
        ),
        (
            "pr",
            ou_nul(pr, |(pr, ci)| {
                objet(&[
                    ("number", pr.numero.to_string()),
                    ("url", texte(&pr.url)),
                    ("head", texte(&pr.sha)),
                    ("ci", ou_nul(ci, couleur_dite)),
                ])
            }),
        ),
        ("refusal", refus(vague.refus_de_forge.as_ref())),
        ("tasks", liste(mains)),
    ])
}

/// Une preuve que Lydite a jouée (`vague.preuve`) : laquelle, la tâche et la tentative qu'elle juge, et ses heures.
fn dire_la_preuve(PreuveVague { vague, jouee, heures }: &PreuveVague) -> String {
    let (genre, main, tentative) = match jouee {
        Jouee::Base => ("base", None, None),
        Jouee::Tache { main, tentative } => ("task", Some(main), Some(tentative)),
        Jouee::RougeDAbord { main, tentative } => ("red_first", Some(main), Some(tentative)),
        Jouee::Fusion { main } => ("merge", Some(main), None),
    };
    objet(&[
        ("kind", texte(genre)),
        ("task", ou_nul(main, |k| texte(&format!("main-{vague}-{k}")))),
        ("attempt", ou_nul(tentative, |n| n.to_string())),
        ("started", texte(&heures.debut)),
        ("ended", texte(&heures.fin)),
    ])
}

fn dire_la_main(vague: &Vague, k: usize, etat: EtatDeMain<'_>) -> String {
    let rien = Main::default();
    let main = vague.mains.get(&k).unwrap_or(&rien);
    let (mot, foi) = match etat {
        EtatDeMain::Assemblee => ("assembled", "observed"),
        EtatDeMain::Refusee { .. } => ("refused", "observed"),
        EtatDeMain::Impossible => ("impossible", "declared"),
        EtatDeMain::Classee(foi) => ("set_aside", foi_dite(foi)),
        EtatDeMain::Prise(foi) => ("taken", foi_dite(foi)),
        EtatDeMain::Interrompue(_) => ("interrupted", "inferred"),
        EtatDeMain::SansNouvelles(_) => ("silent", "inferred"),
        EtatDeMain::EnCours(_) => ("running", "inferred"),
        EtatDeMain::Attente(_) => ("waiting", "inferred"),
    };
    let (preuve, objectif) = main.demande.as_ref().map(|(preuve, objectif)| (preuve, objectif)).unzip();
    let titre = objectif.and_then(|objectif| objectif.lines().map(str::trim).find(|ligne| !ligne.is_empty()));
    let depend = main.tache.iter().flat_map(|(_, depend)| depend).map(|id| texte(id));
    let tentatives = main.tentatives.iter().map(|(n, tentative)| dire_la_tentative(main, *n, tentative));
    objet(&[
        ("name", texte(&format!("main-{}-{k}", vague.id))),
        ("id", ou_nul(main.tache.as_ref(), |(id, _)| texte(id))),
        ("title", ou_nul(titre, texte)),
        ("depends", liste(depend)),
        ("proof", ou_nul(preuve.or(vague.verifier.as_ref()), |preuve| texte(preuve))),
        ("state", texte(mot)),
        ("faith", texte(foi)),
        ("refusal", refus(main.issue.as_ref())),
        ("merged", ou_nul(main.fusion.as_ref().filter(|_| mot == "assembled"), |sha| texte(sha))),
        ("card", ou_nul(main.fiche.as_ref(), fiche)),
        ("cost", cout(main.tentatives.values())),
        ("attempts", liste(tentatives)),
    ])
}

fn dire_la_tentative(main: &Main, n: usize, tentative: &Tentative) -> String {
    let ou_texte = |valeur: Option<&String>| ou_nul(valeur, |valeur| texte(valeur));
    let rouge = matches!(tentative.couleur, Some((Couleur::Rouge, _)));
    let mur = tentative.mur.map(|mur| match mur {
        Mur::Exige => "required",
        Mur::Demande => "requested",
        Mur::Natif => "native",
    });
    let jetons = (!tentative.jetons.is_empty()).then(|| liste(tentative.jetons.iter().map(jetons_dits)));
    let rouges = tentative.rouges.iter().map(|vu| texte(vu.rsplit_once(' ').map_or(vu, |(fichier, _)| fichier)));
    objet(&[
        ("n", n.to_string()),
        ("started", ou_texte(tentative.debut.as_ref())),
        ("deadline", ou_texte(main.echeances.get(&n))),
        ("ended", ou_texte(tentative.fin.as_ref())),
        ("outcome", ou_nul(tentative.couleur, |(couleur, _)| couleur_dite(couleur))),
        ("faith", ou_nul(tentative.couleur, |(_, foi)| texte(foi_dite(foi)))),
        ("reason", ou_texte(rouge.then_some(&tentative.texte))),
        ("outage", ou_nul(main.coupures.get(&n), |statut| statut.to_string())),
        ("model", ou_texte(tentative.modele.as_ref())),
        ("effort", ou_texte(tentative.effort.as_ref())),
        ("provider", ou_texte(tentative.fournisseur.as_ref())),
        ("wall_asked", ou_nul(mur, texte)),
        ("wall_active", ou_nul(tentative.mur_actif, |actif| actif.to_string())),
        ("red_seen", liste(rouges)),
        ("tokens", ou_nul(jetons, |jetons| jetons)),
        ("duration_ms", ou_nul(tentative.duree_ms, |ms| ms.to_string())),
        ("turns", ou_nul(tentative.tours, |tours| tours.to_string())),
    ])
}

/// Les jetons d'un modèle de la tentative (`main.usage`). La réflexion n'y est pas : la sortie la contient déjà, et le
/// fil la dit nulle quand il l'ignore (une main tuée avant son résultat).
fn jetons_dits((modele, jetons): &(String, Jetons)) -> String {
    objet(&[
        ("model", texte(modele)),
        ("input", jetons.entree.to_string()),
        ("output", jetons.sortie.to_string()),
        ("cache_read", jetons.cache_lu.to_string()),
        ("cache_write", jetons.cache_ecrit.to_string()),
    ])
}

/// La fiche d'une tâche (`vague.fiche`) ; `null` pour tout autre événement.
fn fiche(evenement: &Evenement) -> String {
    let Evenement::Fiche {
        modele,
        relance,
        effort,
        effort_relance,
        fichiers,
        critique,
        rouge,
        empreintes,
        proteges,
        ..
    } = evenement
    else {
        return "null".into();
    };
    let ou_texte = |valeur: &Option<String>| ou_nul(valeur.as_deref(), texte);
    let chemins = |chemins: &[String]| liste(chemins.iter().map(|chemin| texte(chemin)));
    let epingles = empreintes.iter().filter_map(|epingle| epingle.rsplit_once(' '));
    let epingles = epingles.map(|(file, sha256)| objet(&[("file", texte(file)), ("sha256", texte(sha256))]));
    objet(&[
        ("files", ou_nul(fichiers.as_deref(), chemins)),
        ("protected", chemins(proteges)),
        ("critical", critique.to_string()),
        ("model", ou_texte(modele)),
        ("retry_model", ou_texte(relance)),
        ("effort", ou_texte(effort)),
        ("retry_effort", ou_texte(effort_relance)),
        ("red_first", rouge.is_some().to_string()),
        ("red_files", {
            // Une chaîne par essai, ses fichiers séparés par une espace : la liste est celle des fichiers.
            let nommes: Vec<String> = match rouge {
                Some(Rouge::Nommes(essais)) => {
                    essais.iter().flat_map(|essai| essai.split(' ')).map(str::to_string).collect()
                }
                _ => Vec::new(),
            };
            chemins(&nommes)
        }),
        ("pins", liste(epingles)),
    ])
}

/// La dépense de ces tentatives, en micro-dollars : l'estimée ([`Base::Estime`]), l'équivalent annoncé sous
/// l'abonnement, et le nombre de celles dont une part au moins est inconnue, sans usage au fil ou d'une base inconnue.
fn cout<'a>(tentatives: impl Iterator<Item = &'a Tentative>) -> String {
    let (mut estime, mut abonnement, mut inconnues) = (0u64, 0u64, 0u64);
    for Tentative { usages, .. } in tentatives {
        inconnues += u64::from(usages.is_empty() || usages.iter().any(|(base, _)| *base == Base::Inconnu));
        for (base, micro_dollars) in usages {
            let somme = match base {
                Base::Estime => &mut estime,
                Base::Forfait => &mut abonnement,
                Base::Inconnu => continue,
            };
            *somme = somme.saturating_add(*micro_dollars);
        }
    }
    objet(&[
        ("estimated_micro_dollars", estime.to_string()),
        ("subscription_micro_dollars", abonnement.to_string()),
        ("unknown_attempts", inconnues.to_string()),
    ])
}

/// Un refus, d'une tâche ou de la forge ; `null` sans, et pour une tâche assemblée.
fn refus(issue: Option<&Issue>) -> String {
    let Some(Issue::Refusee { code, regle, preuve, correction }) = issue else { return "null".into() };
    objet(&[("code", code.to_string()), ("rule", texte(regle)), ("seen", texte(preuve)), ("fix", texte(correction))])
}

fn foi_dite(foi: Foi) -> &'static str {
    if foi == Foi::Constate { "observed" } else { "declared" }
}

fn couleur_dite(couleur: Couleur) -> String {
    texte(if couleur == Couleur::Vert { "green" } else { "red" })
}

fn ou_nul<T>(valeur: Option<T>, dire: impl FnOnce(T) -> String) -> String {
    valeur.map_or_else(|| "null".into(), dire)
}

/// Ce que dit le `vague.ouverte` de la vague ; `null` si le fil ne l'a pas (`n` vaut alors 0).
fn dite(vague: &Vague, valeur: &str) -> String {
    ou_nul((vague.n > 0).then_some(valeur), texte)
}

fn non_vide(instant: &str) -> String {
    ou_nul(Some(instant).filter(|instant| !instant.is_empty()), texte)
}

fn liste(valeurs: impl Iterator<Item = String>) -> String {
    format!("[{}]", valeurs.collect::<Vec<_>>().join(","))
}
