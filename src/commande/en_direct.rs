//! `lydite status --live` : où en est le lancement qui tient le dossier, d'après le fichier qu'il réécrit à chaque
//! étape ([`crate::branchements::direct`]). Le fil ne se lit pas. La sonde du dossier dit seule si un lancement court :
//! un fichier resté sans lancement est dit périmé, et ce qu'il porte ne se montre pas.

use std::path::Path;
use std::process::ExitCode;

use crate::branchements::direct::{self, Direct, FICHIER, MainEnRoute};
use crate::branchements::dossier::{self, sonder};
use crate::coeur::erreur::Refus;
use crate::coeur::fil::maintenant;
use crate::coeur::texte::en_ligne;
use crate::conduite::publication::{duree_dite, millisecondes};

pub(crate) fn direct_cmd() -> Result<ExitCode, Refus> {
    let dossier = dossier::dossier()?;
    let (texte, code) = voir(&dossier, &mut || sonder(&dossier))?;
    super::ecrire(&(texte + "\n")).map(|_| code)
}

/// Ce que `status --live` écrit, et son code : 0 s'il dit où en est un lancement qui court, 1 sinon. Le fichier se lit
/// entre deux sondes qui disent la même chose : un lancement qui commence ou finit pendant la lecture la fait refaire.
fn voir(dossier: &Path, sonder: &mut dyn FnMut() -> Result<bool, Refus>) -> Result<(String, ExitCode), Refus> {
    let mut tenu = sonder()?;
    let lu = loop {
        let lu = direct::lire(dossier, tenu);
        let encore = sonder()?;
        if encore == tenu {
            break lu;
        }
        tenu = encore;
    };
    let texte = match (tenu, lu) {
        (true, Ok(Some(direct))) => return Ok((dire(&direct, maintenant()), ExitCode::SUCCESS)),
        (true, Ok(None)) => format!("A launch is running, but there is no {FICHIER} to say where it stands."),
        (true, Err(vu)) => {
            format!("A launch is running, but where it stands ({FICHIER}) cannot be read: {}", en_ligne(&vu))
        }
        (false, Ok(None)) => "No launch is running.".into(),
        (false, _) => format!(
            "No launch is running. {FICHIER} is stale: the launch that wrote it ended without removing it, probably \
             killed. `lydite status` says the last wave of the journal, which may come from an earlier launch."
        ),
    };
    Ok((texte, ExitCode::FAILURE))
}

/// Le direct d'un lancement qui court, vu à `maintenant`, en millisecondes : l'étape du lancement, puis chaque main en
/// route, puis l'âge du lancement. Un mot inconnu se montre tel quel.
fn dire(direct: &Direct, maintenant: u128) -> String {
    let depuis = |instant: &str| match millisecondes(instant) {
        Some(debut) => duree_dite(maintenant.saturating_sub(debut)),
        None => "an unknown time".into(),
    };
    let genre = match direct.genre.as_deref() {
        None | Some("plan" | "copies") => String::new(),
        Some("ci_retry") => "CI retry: ".into(),
        Some(genre) => format!("{}: ", en_ligne(genre)),
    };
    let pas = match direct.pas.as_str() {
        direct::MAINS => None,
        direct::PREPARE => Some("getting ready, or wrapping up".into()),
        direct::BASE => Some("proof on the base".into()),
        direct::FUSION => {
            let main = en_ligne(direct.main.as_deref().unwrap_or("a hand"));
            Some(format!("merging the work of {main} into the wave branch and replaying the proof"))
        }
        direct::PUBLIE => Some("publishing".into()),
        direct::CI => Some("waiting for the CI of the pull request".into()),
        inconnu => Some(en_ligne(inconnu)),
    };
    let mut lignes: Vec<String> =
        pas.iter().map(|pas| format!("{genre}{pas}, for {}", depuis(&direct.depuis))).collect();
    if pas.is_none() || !direct.mains.is_empty() {
        lignes.push(format!("{genre}{}", compter(&direct.mains)));
    }
    lignes.extend(direct.mains.iter().map(|main| {
        let id = main.id.as_ref().map(|id| format!(" {}", en_ligne(id))).unwrap_or_default();
        let etape = match main.etape.as_str() {
            direct::AU_TRAVAIL => "at work".into(),
            direct::PREUVE => "its proof is playing".into(),
            direct::ROUGE => "its test is playing without its fix, where it must fail".into(),
            direct::EN_PAUSE => "paused after an API outage".into(),
            direct::RENDUE => "done, waiting for Lydite".into(),
            inconnu => en_ligne(inconnu),
        };
        format!("  {}{id}, attempt {}: {etape}, for {}", en_ligne(&main.nom), main.tentative, depuis(&main.depuis))
    }));
    lignes.push(format!("The launch started {} ago.", depuis(&direct.debut)));
    lignes.join("\n")
}

/// Les mains en route, comptées : `2 hands at work, 1 proof playing, 1 hand waiting`. Une étape inconnue se compte à
/// part, sans se deviner.
fn compter(mains: &[MainEnRoute]) -> String {
    let a = |etapes: &[&str]| mains.iter().filter(|main| etapes.contains(&main.etape.as_str())).count();
    let (travail, preuves) = (a(&[direct::AU_TRAVAIL]), a(&[direct::PREUVE, direct::ROUGE]));
    let attente = a(&[direct::EN_PAUSE, direct::RENDUE]);
    let dit = |n: usize, quoi: &str, suite: &str| {
        (n > 0).then(|| format!("{n} {quoi}{} {suite}", if n > 1 { "s" } else { "" }))
    };
    let dits = [
        dit(travail, "hand", "at work"),
        dit(preuves, "proof", "playing"),
        dit(attente, "hand", "waiting"),
        dit(mains.len() - travail - preuves - attente, "hand", "at another stage"),
    ];
    let dits: Vec<String> = dits.into_iter().flatten().collect();
    if dits.is_empty() { "no hand at work".into() } else { dits.join(", ") }
}

#[cfg(test)]
mod tests;
