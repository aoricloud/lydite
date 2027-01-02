//! Le plafond d'un lancement dans une vague : qui part, qui attend, qui est refusé, et ce que chaque main compte. Les
//! mains de ces essais ne partent pas (leur programme n'existe pas) : l'essai rend à leur place un constat et un
//! verdict, une main à la fois, la plus petite d'abord. Le passage d'une vague à l'autre s'essaie où elles s'enchaînent
//! (`decoupage`, `relecture`, `publication`).

use super::*;
use crate::branchements::dossier::demander_l_arret;
use crate::coeur::protocole::{depense_dite, usage_du_resultat};
use crate::conduite::seuil::{Seuil, compte, fixer};

/// Un dollar, en micro-dollars.
const D: u64 = 1_000_000;

/// La part d'une main de ces essais, le `plafond` de son profil.
const PART: u64 = 4 * D;

/// Ce qu'une main rend, à la place de ce qu'elle a rendu ; `None` le garde tel quel.
type Rendue = Option<(Option<Constat>, Result<Pris, Echec>)>;

/// Ce qu'une vague menée rend : les issues, et les mains en route, avec leur tentative, avant chaque message rendu.
type Menees = (Vec<Result<Pris, String>>, Vec<Vec<(usize, usize)>>);

/// Un dossier de Lydite, un dépôt, et un profil Claude Code au `plafond` de 4 $ dont le programme n'existe pas.
struct Banc {
    racine: PathBuf,
    depot: PathBuf,
    kraken: PathBuf,
    profil: Profil,
}

impl Banc {
    /// Sous ce plafond et cette réserve, en micro-dollars ; `None`, sans plafond.
    fn neuf(nom: &str, seuil: Option<(u64, u64)>) -> Banc {
        let racine = racine(nom);
        let (depot, kraken) = (depot(&racine), racine.join("lydite"));
        fs::create_dir_all(&kraken).unwrap();
        let texte = "sorte = claude\nprogramme = lydite-claude-introuvable\nplafond = 4\n";
        let profil = profil_declare(texte, &kraken, &depot);
        if let Some((plafond, reserve)) = seuil {
            fixer(&kraken, &profil, "essai", Seuil { plafond, reserve }, false).unwrap();
        }
        Banc { racine, depot, kraken, profil }
    }

    /// Mène `n` copies de ce rôle. `rendre` reçoit la vague, la main et sa tentative, et dit ce qu'elle rend. Rend les
    /// issues, et les mains en route, avec leur tentative, avant chaque message rendu.
    fn mener(&self, n: usize, role: Role, rendre: &mut dyn FnMut(&mut Vague<'_>, usize, usize) -> Rendue) -> Menees {
        let (base, plan) = (base_du_depot(&self.depot).unwrap(), Plan::copies("objectif", None, n));
        let mut vague = Vague {
            role,
            taches: (0..n).map(|_| Etat::Attente).collect(),
            coupures: vec![0; n],
            precedentes: vec![None; n],
            ..vague_d_une_copie(&lot(), &self.depot, &self.kraken, &self.profil, &plan, &base)
        };
        let (envoi, reception) = mpsc::channel();
        let (mut recus, mut en_route): (Vec<Message>, _) = (Vec::new(), Vec::new());
        thread::scope(|s| {
            loop {
                vague.partir(s, &envoi);
                if vague.en_vol.is_empty() {
                    break;
                }
                let mut parties = vague.en_vol.clone();
                parties.sort_unstable();
                en_route.push(parties);
                while recus.len() < vague.en_vol.len() {
                    recus.push(reception.recv().unwrap());
                }
                let premier = (0..recus.len()).min_by_key(|&rang| recus[rang].main).unwrap();
                let mut message = recus.remove(premier);
                if let Some((constat, verdict)) = rendre(&mut vague, message.main, message.tentative) {
                    (message.rendu.0, message.rendu.2) = (constat, verdict);
                }
                vague.recevoir(s, &envoi, message);
            }
        });
        let issue = |etat: Etat| match etat {
            Etat::Finie(issue) => issue,
            _ => panic!("une tâche n'a pas d'issue"),
        };
        (vague.taches.into_iter().map(issue).collect(), en_route)
    }
}

impl Drop for Banc {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.racine);
    }
}

fn pris() -> Result<Pris, Echec> {
    Ok(Pris { sortie: "PREUVE: vert".into(), prouve: false })
}

/// Le constat d'une main au compte lisible, sous l'abonnement, qui annonce cette dépense ; aucun jeton à zéro dollar.
fn dite(micro_dollars: u64) -> Constat {
    let n = u64::from(micro_dollars > 0);
    let jetons = Jetons { entree: n, sortie: n, ..Jetons::default() };
    let modele = UsageModele { modele: "sonnet".into(), jetons, micro_dollars, base: Some("list".into()) };
    Constat {
        source_cle: Some("none".into()),
        depense_dite: true,
        usage: Usage { jetons, micro_dollars, modeles: vec![modele], ..Usage::default() },
        ..Constat::default()
    }
}

/// Le refus 7027 de cette issue.
fn au_plafond(issue: &Result<Pris, String>) -> &str {
    let refus = issue.as_ref().map(|_| ()).unwrap_err();
    assert!(refus.starts_with("refused (7027): "), "{refus}");
    refus
}

#[test]
fn les_mains_parties_ensemble_tiennent_sous_le_plafond_moins_la_reserve() {
    // Six copies, dont aucune ne dit son compte : chacune vaut sa part entière. 20 $ moins 4 $ en laissent partir
    // quatre ; 12 $ moins 4 $, deux, juste ; un centime de moins, une seule.
    for (plafond, partent) in [(20 * D, 4), (12 * D, 2), (12 * D - 10_000, 1)] {
        let banc = Banc::neuf("seuil-ensemble", Some((plafond, PART)));
        let (issues, en_route) = banc.mener(6, Role::Main, &mut |_, _, _| Some((Some(Constat::default()), pris())));
        assert_eq!(en_route[0].len(), partent, "sous {plafond} : {en_route:?}");
        assert_eq!(en_route.len(), partent, "aucune ne part après elles : {en_route:?}");
        assert_eq!(compte(&banc.kraken), (partent as u64 * PART, 0));
        for (k, issue) in (1..).zip(&issues) {
            if k <= partent {
                assert!(issue.is_ok(), "{k} : {issue:?}");
                continue;
            }
            assert!(au_plafond(issue).contains("does not start: "), "{issue:?}");
            assert_eq!(histoire_de(&fil(&banc.kraken), k), ["refus 7027"], "ni bail, ni début");
            assert!(!noms(&banc.kraken.join("bacs")).iter().any(|nom| nom.ends_with(&format!("-{k}"))), "ni bac");
        }
    }
}

#[test]
fn une_main_finie_moins_cher_que_sa_part_rend_la_difference_et_une_tache_en_attente_part() {
    let banc = Banc::neuf("seuil-rendue", Some((12 * D, PART)));
    let (issues, en_route) = banc.mener(6, Role::Main, &mut |_, _, _| Some((Some(dite(D)), pris())));
    // 8 $ pour les tâches. 1 dépensé et 4 en route n'en laissent pas 4 de plus : la 3 attend, sans être refusée. La 5
    // part juste, sur 4 dépensés ; la 6 n'a plus de place, et plus rien ne court.
    assert_eq!(en_route, [vec![(1, 1), (2, 1)], vec![(2, 1)], vec![(3, 1)], vec![(4, 1)], vec![(5, 1)]]);
    assert!(issues[..5].iter().all(Result::is_ok), "{issues:?}");
    let refus = au_plafond(&issues[5]);
    for dit in ["(6) does not start: this launch has counted $5.00", "$4.00", "$12.00"] {
        assert!(refus.contains(dit), "« {dit} » : {refus}");
    }
    assert_eq!(compte(&banc.kraken), (5 * D, 0));
}

#[test]
fn chaque_main_compte_ce_qu_elle_a_dit_et_sa_part_entiere_si_son_compte_manque() {
    let base = |base: Option<&str>, micro_dollars| {
        let mut constat = dite(micro_dollars);
        constat.usage.modeles[0].base = base.map(String::from);
        constat
    };
    let sans_compte = |micro_dollars| Constat { depense_dite: false, ..dite(micro_dollars) };
    let sous_une_cle = Constat { source_cle: Some("ANTHROPIC_API_KEY".into()), ..dite(3 * D / 2) };
    let erreur = || Err(Echec::Erreur("the hand panicked: x".into()));
    let mut sans_jeton = base(None, 0);
    (sans_jeton.usage.jetons, sans_jeton.usage.modeles[0].jetons) = Default::default();
    let cas: [(&str, Rendue, u64); 14] = [
        ("son compte, sous l'abonnement", Some((Some(dite(3 * D / 2)), pris())), 3 * D / 2),
        ("son compte, sous une clé", Some((Some(sous_une_cle), pris())), 3 * D / 2),
        ("un compte à zéro", Some((Some(Constat { depense_dite: true, ..Constat::default() }), pris())), 0),
        ("coupée avant tout travail, sous un modèle sans jeton", Some((Some(sans_jeton), pris())), 0),
        ("un compte au-delà de sa part", Some((Some(dite(PART + D)), pris())), PART + D),
        ("morte sans un mot", Some((Some(Constat::default()), pris())), PART),
        ("morte en route, une partie dite", Some((Some(sans_compte(D)), pris())), PART),
        ("morte en route, plus que sa part dite", Some((Some(sans_compte(PART + D)), pris())), PART + D),
        ("une dépense sans base connue", Some((Some(base(Some("unknown"), D)), pris())), PART),
        ("la même, au-delà de sa part", Some((Some(base(None, PART + D)), pris())), PART + D),
        ("un fil d'exécution qui panique", Some((None, erreur())), PART),
        ("retenue pendant sa pause", Some((None, Err(Echec::Retenue("x".into())))), 0),
        ("jamais partie, à ses deux tentatives", None, 0),
        ("rouge au compte lisible", Some((Some(dite(D)), erreur())), D),
    ];
    for (nom, rendue, attendu) in cas {
        let banc = Banc::neuf("seuil-compte", Some((100 * D, PART)));
        let (mut rendue, jamais) = (Some(rendue), nom.starts_with("jamais"));
        banc.mener(1, Role::Main, &mut |vague, k, tentative| {
            assert_eq!(compte(vague.fil.dossier()).1, PART, "{nom} : sa part est retenue tant qu'elle court");
            assert_eq!((k, tentative == 1), (1, rendue.is_some()), "{nom}");
            // Une main rouge repart : sa seconde tentative ne coûte rien.
            rendue
                .take()
                .unwrap_or((!jamais).then(|| (Some(Constat { depense_dite: true, ..Constat::default() }), pris())))
        });
        assert_eq!(compte(&banc.kraken), (attendu, 0), "{nom}");
    }
}

/// Deux copies parties, une troisième en attente : la 1 rend `echec` après avoir compté sa part, et la 2 finit après
/// elle en ayant dépensé `seconde`. Rend les issues, les mains en route, et ce que portait la seconde tentative de la
/// 1.
fn une_relance_sans_place(
    banc: &Banc,
    echec: fn() -> Echec,
    seconde: u64,
    pendant: &mut dyn FnMut(),
) -> (Menees, Option<Option<String>>) {
    let mut portee = None;
    let (issues, en_route) = banc.mener(3, Role::Main, &mut |vague, k, tentative| match (k, tentative) {
        (1, 1) => Some((Some(Constat::default()), Err(echec()))),
        (2, 1) => {
            pendant();
            Some((Some(dite(seconde)), pris()))
        }
        (1, _) => {
            portee = Some(vague.precedentes[0].clone());
            Some((Some(dite(0)), pris()))
        }
        _ => Some((Some(dite(0)), pris())),
    });
    ((issues, en_route), portee)
}

#[test]
fn une_relance_sans_place_attend_puis_part_avant_les_autres_avec_l_erreur_d_avant() {
    // La 2 ne coûte rien : la 1 a de quoi repartir, et passe avant la 3, qui n'a pas commencé.
    for (echec, portee) in [
        ((|| Echec::Erreur("la preuve est rouge".into())) as fn() -> Echec, Some("la preuve est rouge")),
        // Une coupure de l'API n'est pas une erreur de la main : elle repart sans contexte.
        (|| Echec::Coupure(529, "surcharge".into()), None),
    ] {
        let banc = Banc::neuf("seuil-relance", Some((12 * D, PART)));
        let ((issues, en_route), vue) = une_relance_sans_place(&banc, echec, 0, &mut || ());
        assert_eq!(en_route, [vec![(1, 1), (2, 1)], vec![(2, 1)], vec![(1, 2)], vec![(3, 1)]]);
        assert_eq!(vue, Some(portee.map(String::from)));
        assert!(issues.iter().all(Result::is_ok), "{issues:?}");
        assert_eq!(compte(&banc.kraken), (PART, 0));
    }
}

#[test]
fn une_relance_sans_place_est_refusee_quand_plus_rien_ne_court() {
    for (echec, dit) in [
        ((|| Echec::Erreur("la preuve est rouge".into())) as fn() -> Echec, "la preuve est rouge"),
        (|| Echec::Coupure(529, "surcharge".into()), "API outage"),
    ] {
        let banc = Banc::neuf("seuil-relance-refusee", Some((12 * D, PART)));
        let ((issues, en_route), vue) = une_relance_sans_place(&banc, echec, D, &mut || ());
        assert_eq!(en_route, [vec![(1, 1), (2, 1)], vec![(2, 1)]]);
        assert_eq!(vue, None, "elle ne repart pas");
        let refus = au_plafond(&issues[0]);
        assert!(refus.contains("(1) is not retried: this launch has counted $5.00"), "{refus}");
        assert!(refus.contains(&format!("its last attempt: {dit}")), "{refus}");
        assert!(issues[1].is_ok() && au_plafond(&issues[2]).contains("does not start: "), "{issues:?}");
        assert_eq!(histoire_de(&fil(&banc.kraken), 1).last().unwrap(), "refus 7027");
    }
}

#[test]
fn un_arret_demande_pendant_qu_une_relance_attend_sa_place_la_retient() {
    // Que la place soit revenue ou non quand la 2 finit, c'est l'arrêt qui la retient, et il dit sa dernière tentative.
    for seconde in [0, D] {
        for (echec, dit) in [
            ((|| Echec::Erreur("la preuve est rouge".into())) as fn() -> Echec, "la preuve est rouge"),
            (|| Echec::Coupure(529, "surcharge".into()), "API outage"),
        ] {
            let banc = Banc::neuf("seuil-relance-arret", Some((12 * D, PART)));
            let mut arreter = || demander_l_arret(&banc.kraken).unwrap();
            let ((issues, _), vue) = une_relance_sans_place(&banc, echec, seconde, &mut arreter);
            assert_eq!(vue, None, "elle ne repart pas");
            let refus = retenue(&issues[0]);
            assert!(refus.contains("is not retried: a stop was asked") && refus.contains(dit), "{refus}");
        }
    }
}

#[test]
fn une_relance_en_attente_garde_son_erreur_quand_le_fil_arrete_la_vague() {
    // Deux copies partent sous une part de 20 $ (le défaut) : la 1 échoue, et sa relance attend la 2. Le fil se casse
    // alors, et la vague s'arrête sur la fin de la 2.
    let racine = racine("seuil-fil-casse");
    let (depot, kraken) = (depot(&racine), racine.join("lydite"));
    let main = main_d_attente(&racine);
    let script = main.last().unwrap();
    let echouer = if cfg!(windows) {
        "@echo off\r\nfor %%I in (.) do set bac=%%~nxI\r\nif \"%bac:~-2%\"==\"-1\" (echo rate& exit 1)\r\n"
    } else {
        "case \"$(pwd)\" in *-1) echo rate; exit 1;; esac\n"
    };
    fs::write(script, format!("{echouer}{}", fs::read_to_string(script).unwrap())).unwrap();
    let (profil, plan) = (Profil::faux(main, DELAI), Plan::copies("objectif", None, 2));
    fixer(&kraken, &profil, "essai", Seuil { plafond: 60 * D, reserve: 20 * D }, false).unwrap();
    let (chemin, cote) = (kraken.join("fil.jsonl"), racine.join("cote"));
    let issues = thread::scope(|s| {
        let vague = s.spawn(|| lancer(&depot, &kraken, &profil, &plan, BAIL));
        attendre("la fin de la 1", &vague, || {
            fs::read_to_string(&chemin).is_ok_and(|fil| fil.contains("main.fin")) && marques(&kraken).len() == 1
        });
        fs::rename(&chemin, &cote).unwrap();
        fs::create_dir(&chemin).unwrap();
        tout_liberer(&kraken, &vague);
        vague.join().unwrap().unwrap().1
    });
    let texte = issues[0].1.as_ref().unwrap_err();
    assert!(texte.starts_with("refused (7012): ") && texte.contains("rate"), "{texte}");
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn une_main_expiree_garde_sa_part_jusqu_a_son_message() {
    let banc = Banc::neuf("seuil-expiree", Some((12 * D, PART)));
    let mut expiree = false;
    let (issues, en_route) = banc.mener(3, Role::Main, &mut |vague, k, _| {
        if !expiree {
            expiree = true;
            for (k, tentative) in vague.baux.expirer(Instant::now() + 10 * BAIL) {
                vague.expirer(k, tentative);
            }
            assert_eq!(compte(vague.fil.dossier()), (0, 2 * PART), "expirées, elles courent encore");
        }
        Some((Some(dite(if k == 1 { D } else { 0 })), pris()))
    });
    // Ce que chacune a coûté se compte à son message, bien qu'il soit périmé, et la 3 part alors sur la place rendue.
    assert_eq!(en_route, [vec![(1, 1), (2, 1)], vec![(2, 1)], vec![(3, 1)]]);
    assert!(issues[..2].iter().all(|issue| issue.as_ref().unwrap_err().starts_with("refused (7004)")), "{issues:?}");
    assert_eq!(compte(&banc.kraken), (D, 0));
}

#[test]
fn seule_une_relecture_prend_la_reserve() {
    // 8 $ dépensés sur 12, dont 4 de réserve : il ne reste que la réserve.
    for (role, part) in [
        (Role::Relecteur, true),
        (Role::Main, false),
        (Role::Decoupeur, false),
        (Role::Correction, false),
        (Role::Relance, false),
    ] {
        let banc = Banc::neuf("seuil-roles", Some((12 * D, PART)));
        banc.mener(2, Role::Main, &mut |_, _, _| Some((Some(Constat::default()), pris())));
        assert_eq!(compte(&banc.kraken), (2 * PART, 0));
        let (issues, _) = banc.mener(1, role, &mut |_, _, _| Some((Some(Constat::default()), pris())));
        assert_eq!(issues[0].is_ok(), part, "{role:?} : {issues:?}");
        assert!(part || au_plafond(&issues[0]).contains("whose last $4.00 are kept for a review"), "{issues:?}");
        // Le conseil suit le rôle : un travail pas relu, à corriger ou à CI rouge n'est pas à prendre.
        let conseil =
            |refus: &str| (refus.contains("bring them into your base"), refus.contains("do not take that work"));
        let a_prendre = matches!(role, Role::Main | Role::Decoupeur);
        assert!(part || conseil(au_plafond(&issues[0])) == (a_prendre, !a_prendre), "{role:?} : {issues:?}");
        // La réserve prise, un relecteur n'a plus rien non plus : c'est le plafond qui le borne.
        if part {
            let (issues, _) = banc.mener(1, role, &mut |_, _, _| Some((Some(Constat::default()), pris())));
            let refus = au_plafond(&issues[0]);
            assert!(refus.contains("counted $12.00") && !refus.contains("kept for a review"), "{refus}");
            assert_eq!(conseil(refus), (false, true), "{refus}");
        }
    }
}

#[test]
fn une_main_qui_depasse_sa_part_prend_sur_la_reserve_et_la_relecture_n_a_plus_sa_place() {
    let banc = Banc::neuf("seuil-depassement", Some((2 * PART, PART)));
    let (issues, _) = banc.mener(1, Role::Main, &mut |_, _, _| Some((Some(dite(PART + D + 1)), pris())));
    assert!(issues[0].is_ok(), "{issues:?}");
    let (issues, _) = banc.mener(1, Role::Relecteur, &mut |_, _, _| Some((Some(dite(D)), pris())));
    // Dit au centime supérieur : une dépense ne se dit pas plus basse qu'elle ne l'est.
    assert!(au_plafond(&issues[0]).contains("counted $5.01"), "{issues:?}");
    assert_eq!(compte(&banc.kraken), (PART + D + 1, 0), "le relecteur n'est pas parti");
}

#[test]
fn le_cout_d_une_main_vient_de_sa_vraie_ligne_result_a_la_bonne_base() {
    let constat = |ligne: &str| {
        let ligne = crate::coeur::json::document(ligne.trim_end()).unwrap();
        Constat {
            usage: usage_du_resultat(&ligne),
            source_cle: Some("none".into()),
            depense_dite: depense_dite(&ligne),
            ..Constat::default()
        }
    };
    let lu = |texte: &str| crate::coeur::profil::lire("essai", texte, None, None).unwrap();
    let chez_anthropic = lu("sorte = claude\nplafond = 4\n");
    // Sous l'abonnement, l'équivalent que Claude Code annonce ; son total, s'il en dit plus que le détail.
    let abonnement = include_str!("../../../coeur/protocole/exemples/result-abonnement.json");
    assert_eq!(cout_de("haiku", &chez_anthropic, Some(&constat(abonnement))), 2_403);
    let sans_detail = abonnement.replace(r#""costUSD":0.00240322,"#, "");
    assert_ne!(sans_detail, abonnement);
    assert_eq!(cout_de("haiku", &chez_anthropic, Some(&constat(&sans_detail))), 2_403);
    // Des jetons et aucun dollar qui se lise, un champ renommé par exemple : le compte manque, et la main vaut sa part.
    // Chez un fournisseur, ce montant ne sert pas.
    let sans_dollar = sans_detail.replace("total_cost_usd", "total_cost");
    assert_eq!(cout_de("haiku", &chez_anthropic, Some(&constat(&sans_dollar))), PART);
    // Les sous-agents sont au détail, et non au total : la main compte ce qu'il dit, et non sa part entière.
    let sous_agent = concat!(
        r#""modelUsage":{"claude-sonnet-5-5":{"inputTokens":900,"outputTokens":800,"cacheReadInputTokens":0,"#,
        r#""cacheCreationInputTokens":0,"costUSD":0.5,"costBasis":"list"},"#
    );
    let avec = abonnement.replace(r#""modelUsage":{"#, sous_agent);
    assert_eq!(cout_de("haiku", &chez_anthropic, Some(&constat(&avec))), 502_403);
    // Chez un fournisseur, le prix du profil, et non le coût que Claude Code annonce ; sans prix, la part.
    let deepseek = include_str!("../../../coeur/protocole/exemples/result-deepseek.json");
    let api = "sorte = claude\nplafond = 4\napi = https://api.exemple.test/anthropic\ncle = CLE_ESSAI\n";
    let prix = lu(&format!("{api}prix = deepseek-flash 1 2\n"));
    assert_eq!(cout_de("deepseek-flash", &prix, Some(&constat(deepseek))), 11_238);
    let sans_total = deepseek.replace("total_cost_usd", "total_cost");
    assert_eq!(cout_de("deepseek-flash", &prix, Some(&constat(&sans_total))), 11_238);
    assert_eq!(cout_de("deepseek-flash", &lu(api), Some(&constat(deepseek))), PART);
    // Une main de la sorte `commande` se paie de même au prix du profil, et non au total qu'elle annonce ; s'il dit
    // plus que n'en valent ses jetons, son compte se contredit, et elle vaut sa part.
    let commande = lu(&comptes::commande("4"));
    let mut de_commande = Constat { compte: true, depense_dite: false, ..constat(deepseek) };
    assert!(de_commande.usage.micro_dollars > 3_373);
    assert_eq!(cout_de(comptes::MODELE, &commande, Some(&de_commande)), PART);
    de_commande.usage.micro_dollars = 3_372;
    de_commande.usage.modeles.clear();
    assert_eq!(cout_de(comptes::MODELE, &commande, Some(&de_commande)), 3_373);
}

#[test]
fn le_cout_d_une_tentative_est_au_prix_du_modele_de_sa_tache_puis_de_sa_relance() {
    // Un modèle que Claude Code appelle de lui-même, sans prix au profil, se paie comme celui de la tentative.
    let banc = Banc::neuf("seuil-modele", None);
    let texte = "sorte = claude\nplafond = 4\napi = https://api.exemple.test/anthropic\ncle = CLE_ESSAI\n\
                 modele = m\nrelance = m\nprix = m 1 1, tache 10 10, reprise 100 100\n";
    let profil = crate::coeur::profil::lire("essai", texte, None, None).unwrap();
    let (base, mut plan) = (base_du_depot(&banc.depot).unwrap(), Plan::copies("objectif", None, 1));
    (plan.taches[0].modele, plan.taches[0].relance) = (Some("tache".into()), Some("reprise".into()));
    let mut vague = vague_d_une_copie("v", &banc.depot, &banc.kraken, &profil, &plan, &base);
    let mut constat = dite(D);
    constat.usage.modeles[0].modele = "un-autre".into();
    let rendu: Rendu = (Some(constat), None, pris(), None, Vec::new());
    for (precedente, cout) in [(None, 20), (Some("rouge".to_string()), 200)] {
        vague.precedentes = vec![precedente];
        assert_eq!(vague.cout(1, &rendu), cout);
    }
}

#[test]
fn la_garde_du_claude_se_rejoue_avant_le_depart_d_une_relance_qui_a_attendu() {
    // L'essai pose lui-même un fichier sous le `.claude/` du bac de la 1 pendant qu'elle attend sa place.
    for echec in [(|| Echec::Erreur("rouge".into())) as fn() -> Echec, || Echec::Coupure(529, "surcharge".into())] {
        let banc = Banc::neuf("seuil-garde", Some((12 * D, PART)));
        let mut poser = || {
            let bacs = banc.kraken.join("bacs");
            let bac = noms(&bacs).into_iter().find(|nom| nom.ends_with("-1")).unwrap();
            ecrire(&bacs.join(bac), ".claude/settings.json", "{}");
        };
        let ((issues, _), vue) = une_relance_sans_place(&banc, echec, 0, &mut poser);
        assert_eq!(vue, None, "elle ne repart pas");
        let refus = issues[0].as_ref().unwrap_err();
        assert!(refus.starts_with("refused (7006): ") && refus.contains(".claude/settings.json"), "{refus}");
        assert_eq!(histoire_de(&fil(&banc.kraken), 1).last().unwrap(), "refus 7006", "ni bail, ni début");
        assert!(issues[1].is_ok() && issues[2].is_ok(), "les autres vont au bout : {issues:?}");
    }
}

#[test]
fn un_arret_vu_juste_avant_le_bail_d_une_reprise_dit_qu_elle_ne_repart_pas() {
    let banc = Banc::neuf("seuil-arret-reprise", None);
    let (base, plan) = (base_du_depot(&banc.depot).unwrap(), Plan::copies("objectif", None, 1));
    let mut vague = vague_d_une_copie(&lot(), &banc.depot, &banc.kraken, &banc.profil, &plan, &base);
    let (envoi, reception) = mpsc::channel();
    thread::scope(|s| {
        vague.depart(s, &envoi, 1, None, false);
        let message = reception.recv().unwrap();
        // Son bail se conclut, comme à la réception d'une coupure ; l'ordre arrive ensuite.
        vague.en_vol.clear();
        vague.baux.conclure(1, message.tentative).unwrap();
        demander_l_arret(&banc.kraken).unwrap();
        vague.depart(s, &envoi, 1, None, true);
    });
    let Etat::Finie(issue) = &vague.taches[0] else { panic!("la tâche a une issue") };
    let refus = retenue(issue);
    assert!(refus.contains("is not retried: ") && refus.contains("its last attempt: API outage"), "{refus}");
}

#[test]
fn une_tache_au_plafond_fait_sauter_ses_dependantes_et_la_vague_garde_ce_qui_est_pris() {
    let racine = racine("seuil-dependante");
    let (depot, kraken) = (depot(&racine), racine.join("lydite"));
    // Une main nue ne rend pas de compte : elle vaut sa part, 20 $. d attend c, et la précède dans le plan.
    let profil = Profil::faux(main_de_vague(&racine), DELAI);
    fixer(&kraken, &profil, "essai", Seuil { plafond: 40 * D, reserve: 20 * D }, false).unwrap();
    let plan = plan(&[
        "plan 1",
        "objectif : o",
        "preuve : exit 0",
        "tache a",
        "    a",
        "tache d",
        "depend : c",
        "    d",
        "tache c",
        "    c",
    ]);
    let (branche, issues) = lancer(&depot, &kraken, &profil, &plan, BAIL).unwrap();
    assemblee(&issues[0].0, &issues[0].1);
    refusee(&issues[1].0, &issues[1].1, 7011);
    refusee(&issues[2].0, &issues[2].1, 7027);
    assert_eq!(fichiers(&depot, &branche.unwrap()), [format!("{}.txt", issues[0].0)]);
    let _ = fs::remove_dir_all(&racine);
}

#[test]
fn un_plafond_qui_ne_peut_pas_marcher_est_refuse_en_6044_et_dit_les_plus_petits() {
    let banc = Banc::neuf("seuil-6044", None);
    let fixer = |plafond, reserve| fixer(&banc.kraken, &banc.profil, "essai", Seuil { plafond, reserve }, false);
    // Une part pour la relecture, et une au moins pour le reste.
    let cent = 10_000;
    for (plafond, reserve) in [
        (2 * PART - cent, PART),
        (100 * D, PART - cent),
        (9 * D, 6 * D),
        // Une réserve au-delà du plafond.
        (PART, 2 * PART),
        (u64::MAX - cent, u64::MAX - cent),
    ] {
        let refus = fixer(plafond, reserve).unwrap_err();
        assert_eq!((refus.code.numero(), refus.code.nom()), (6044, "lancer.plafond_trop_bas"), "{refus}");
        // Les deux conditions, puis la plus petite paire, qui passe, comme l'essai le montre plus bas.
        for dit in ["at least 4.00. ", "at least 4.00 more than", "`--ceiling 8.00 --review-reserve 4.00`"] {
            assert!(refus.correction.contains(dit), "« {dit} » : {refus}");
        }
        assert!(refus.correction.contains("one other hand:") && refus.correction.contains("lydite accept"), "{refus}");
        // Des montants à recopier : une coquille prendrait `$40` pour une variable.
        assert!(!refus.correction.contains('$'), "{refus}");
    }
    // Un travail à découper compte une main de plus : sans elle, le découpeur serait payé pour rien.
    let decouper =
        |plafond| super::seuil::fixer(&banc.kraken, &banc.profil, "essai", Seuil { plafond, reserve: PART }, true);
    let refus = decouper(3 * PART - cent).unwrap_err();
    assert_eq!(refus.code.numero(), 6044, "{refus}");
    let dit = "the hand that splits the work and the one of a task: at least 8.00 more than";
    assert!(refus.correction.contains(dit), "{refus}");
    assert!(refus.correction.contains("`--ceiling 12.00 --review-reserve 4.00`"), "{refus}");
    assert_eq!(decouper(3 * PART), Ok(()));
    for (plafond, reserve) in [(2 * PART, PART), (10 * D, 6 * D), (u64::MAX, PART)] {
        assert_eq!(fixer(plafond, reserve), Ok(()), "{plafond} {reserve}");
    }
    // Chaque lancement compte depuis zéro.
    fixer(2 * PART, PART).unwrap();
    banc.mener(1, Role::Main, &mut |_, _, _| Some((Some(dite(D)), pris())));
    assert_eq!(compte(&banc.kraken), (D, 0));
    fixer(2 * PART, PART).unwrap();
    assert_eq!(compte(&banc.kraken), (0, 0));
}

/// Chaque ligne du fil : son type et ses champs, dans l'ordre, sans leurs valeurs.
fn formes_du_fil(kraken: &Path) -> Vec<String> {
    let fil = fs::read_to_string(kraken.join("fil.jsonl")).unwrap();
    let forme = |ligne: &str| {
        let genre = ligne.split_once(r#""type":""#).unwrap().1.split('"').next().unwrap().to_string();
        // Chaque bout finit par une clé, sauf le dernier, qui est une valeur.
        let mut bouts: Vec<&str> = ligne.split(r#"":"#).collect();
        bouts.pop();
        let cles = bouts.iter().filter_map(|bout| bout.rsplit(['{', ',']).next()?.strip_prefix('"'));
        format!("{genre} {}", cles.collect::<Vec<_>>().join(" "))
    };
    fil.lines().map(forme).collect()
}

#[test]
fn sans_plafond_le_fil_est_celui_d_avant_et_avec_lui_il_n_a_qu_une_ligne_de_plus() {
    let jouer = |seuil: Option<Seuil>| {
        let racine = racine("seuil-sans");
        let (depot, kraken) = (depot(&racine), racine.join("lydite"));
        let profil = Profil::faux(main_de_vague(&racine), DELAI);
        if let Some(seuil) = seuil {
            fixer(&kraken, &profil, "essai", seuil, false).unwrap();
        }
        let plan = plan(&["plan 1", "objectif : o", "preuve : exit 0", "tache a", "    a"]);
        assert!(lancer(&depot, &kraken, &profil, &plan, BAIL).unwrap().1[0].1.is_ok());
        let formes = formes_du_fil(&kraken);
        let _ = fs::remove_dir_all(&racine);
        formes
    };
    let sans = jouer(None);
    // Relevé sur `main` avant ce plafond : chaque ligne, et ses champs après ceux de l'enveloppe et la vague.
    let preuve = ("vague.preuve", "sorte main tentative debut fin");
    let d_avant = [
        ("vague.ouverte", "n depot verifier objectif"),
        ("vague.assemblage", "branche base preuve"),
        ("vague.tache", "main id depend preuve objectif"),
        ("vague.fiche", "main modele relance effort effort_relance fichiers critique rouge empreintes proteges foi"),
        preuve,
        ("vague.lancement", "version plan"),
        ("main.bail", "main tentative echeance"),
        ("main.debut", "main tentative"),
        ("main.consigne", "main tentative role consigne systeme lecons ecartees mesure"),
        ("main.fin", "main tentative couleur foi texte verif"),
        preuve,
        ("main.verdict", "main verdict foi"),
        ("main.gel", "main sha"),
        ("vague.fusion", "main sha verif foi"),
        preuve,
    ];
    let enveloppe = "v seance seq instant origine origine_foi type vague";
    assert_eq!(sans, d_avant.map(|(genre, champs)| format!("{genre} {enveloppe} {champs}")));
    // Une ligne de plus, à l'ouverture, avant la preuve de la base ; aucune autre ne change.
    let mut avec = jouer(Some(Seuil { plafond: 100 * D, reserve: 20 * D }));
    assert_eq!(avec.len(), sans.len() + 1, "{avec:?}");
    assert_eq!(avec.remove(4), "vague.seuil v seance seq instant origine origine_foi type vague plafond reserve");
    assert_eq!(avec, sans);
}

#[test]
fn une_cle_refusee_passe_avant_le_plafond_pour_une_tentative_qui_attend_sa_place() {
    // Deux mains partent, sous 8 $. La première rougit : sa relance attend une place, que la seconde tient. La seconde
    // finit sur une clé refusée : que sa place revienne ou qu'elle l'ait dépensée, rien ne repart, et c'est la clé que
    // chacune dit, non le plafond.
    for coute in [0, PART] {
        let banc = Banc::neuf("seuil-cle", Some((12 * D, PART)));
        let mut suspendue = false;
        let (issues, en_route) = banc.mener(3, Role::Main, &mut |vague, main, _| {
            suspendue |= matches!(vague.taches[0], Etat::Suspendue { .. });
            match main {
                1 => Some((Some(dite(PART)), Err(Echec::Erreur("rouge".into())))),
                _ => Some((
                    Some(Constat { cle_refusee: true, ..dite(coute) }),
                    Err(Echec::CleRefusee("API Error: 401".into())),
                )),
            }
        });
        assert!(suspendue, "la relance attendait");
        assert_eq!(en_route, [vec![(1, 1), (2, 1)], vec![(2, 1)]], "aucune main de plus, à {coute}");
        for (issue, dit) in issues.iter().zip(["(1) is not retried: ", "(2): ", "(3) does not start: "]) {
            let refus = issue.as_ref().map(|_| ()).unwrap_err();
            assert!(refus.starts_with("refused (7025): ") && refus.contains(dit), "{coute}, {dit} : {refus}");
            // Les ids des mains, que ce refus porte, sont des chiffres : le plafond se cherche par son mot.
            assert!(refus.contains("HTTP 401") && !refus.contains("ceiling"), "{refus}");
        }
        assert!(issues[0].as_ref().map(|_| ()).unwrap_err().contains("its last attempt: rouge"), "{issues:?}");
        assert_eq!(compte(&banc.kraken), (PART + coute, 0), "rien ne court plus");
        let refus_au_fil = |k: usize| histoire_de(&fil(&banc.kraken), k).last().cloned();
        assert_eq!([1, 2, 3].map(refus_au_fil), [(); 3].map(|()| Some("refus 7025".to_string())));
    }
}

/// Claude Code tient et dit lui-même le plafond des siennes : Lydite ne le devine pas de leurs jetons. Une main Claude
/// Code chez un autre fournisseur, dont les jetons valent le `plafond` du profil à son `prix`, repart comme une autre.
#[test]
fn une_main_claude_code_dont_les_jetons_valent_son_plafond_repart_comme_avant() {
    let mut banc = Banc::neuf("seuil-claude", None);
    let texte = "sorte = claude\nprogramme = lydite-claude-introuvable\nmodele = flash\nrelance = flash\nplafond = 4\n\
                 api = https://api.exemple.test/anthropic\ncle = CLE_ESSAI\nprix = flash 1 2\n";
    banc.profil = profil_declare(texte, &banc.kraken, &banc.depot);
    banc.profil.fournir(|_| Some("leurre".into())).unwrap();
    let echecs: [fn() -> Echec; 3] = [
        || Echec::Erreur("rouge".into()),
        || Echec::Contredite("non".into()),
        || Echec::Coupure(529, "API Error: 529".into()),
    ];
    for echec in echecs {
        let (issues, en_route) = banc.mener(1, Role::Main, &mut |vague, k, tentative| {
            // Deux millions de jetons de sortie, à 2 $ le million.
            let jetons = Jetons { sortie: 2_000_000, ..Jetons::default() };
            let usage = Usage { jetons, ..Usage::default() };
            let constat = Constat { depense_dite: true, usage, ..Constat::default() };
            let profil = profil_de(vague.profil, &vague.plan.taches[0]);
            assert_eq!(vague.usages(k, tentative, &constat).len(), 1);
            assert_eq!(estimer(&jetons, &profil.prix("flash").unwrap()), PART);
            Some((Some(constat), if tentative == 1 { Err(echec()) } else { pris() }))
        });
        assert_eq!(en_route, [vec![(1, 1)], vec![(1, 2)]], "{issues:?}");
        assert!(issues[0].is_ok(), "{issues:?}");
    }
}
