use super::*;
use crate::coeur::fil::instant;
use crate::essais::mains::bac_jetable;
use std::time::Duration;

#[test]
fn une_preuve_partie_a_sa_sortie_et_ses_heures_quelle_que_soit_son_issue_et_les_autres_n_en_ont_pas() {
    let (dir, bac) = bac_jetable("heures");
    let journal = dir.join("journal.tmp");
    let patient = Profil::faux(Vec::new(), Duration::from_secs(30));
    let presse = Profil::faux(Vec::new(), Duration::from_millis(200));
    let lente = if cfg!(windows) { "ping -n 3 127.0.0.1 >nul" } else { "sleep 2" };
    for (profil, commande, attendue) in [
        (&patient, "echo fait", FinDuRejeu::Verte),
        (&patient, "echo fait && exit 3", FinDuRejeu::Rouge),
        (&presse, lente, FinDuRejeu::Delai),
    ] {
        let avant = instant(maintenant());
        let (datee, issue, fin) = rejouer_a_l_heure(profil, commande, &bac, &journal);
        let apres = instant(maintenant());
        assert_eq!((issue.is_ok(), fin), (attendue == FinDuRejeu::Verte, attendue), "{commande} : {issue:?}");
        let (verif, Heures { debut, fin }) = datee.unwrap_or_else(|| panic!("{commande} est partie"));
        assert_eq!(verif.contains("fait"), attendue != FinDuRejeu::Delai, "{verif}");
        assert!(avant <= debut && debut <= fin && fin <= apres, "{commande} : {avant} {debut} {fin} {apres}");
    }
    // Rien ne joue : une commande blanche, ou un journal qui ne se crée pas. Ni sortie, ni heures.
    for (commande, journal) in [("  ", journal), ("echo fait", dir.join("absent").join("journal.tmp"))] {
        let (datee, issue, fin) = rejouer_a_l_heure(&patient, commande, &bac, &journal);
        assert_eq!((datee, issue.is_err(), fin), (None, true, FinDuRejeu::Autre), "{commande:?}");
    }
    crate::essais::effacer(&dir);
}
