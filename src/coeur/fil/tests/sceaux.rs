//! Les sceaux du fil, vérifiés en une seule passe : le même jugement que hachés un à un, et le travail d'une lecture.

use super::*;
use crate::coeur::empreinte::BLOCS;

/// Le premier sceau rompu, comme il se cherchait avant la passe unique : chaque sceau reprend le fil à son début.
fn un_a_un<'a>(fil: &[u8], sceaux: &'a [SceauLu]) -> Option<&'a SceauVague> {
    let tient = |lu: &SceauLu| {
        let Ok(octets) = usize::try_from(lu.sceau.octets) else { return false };
        octets <= lu.debut && fil.get(..octets).is_some_and(|avant| hex(&sha256(avant)) == lu.sceau.empreinte)
    };
    sceaux.iter().find(|lu| !tient(lu)).map(|lu| &lu.sceau)
}

/// La passe unique rend le même sceau, à la même place dans la liste : deux sceaux égaux n'y sont pas le même.
fn meme_jugement(fil: &[u8], sceaux: &[SceauLu], quoi: &str) -> Option<usize> {
    let place = |rompu: Option<&SceauVague>| {
        rompu.map(|rompu| sceaux.iter().position(|lu| std::ptr::eq(&raw const lu.sceau, rompu)).unwrap())
    };
    let (passe, ancien) = (place(premier_sceau_rompu(fil, sceaux)), place(un_a_un(fil, sceaux)));
    assert_eq!(passe, ancien, "{quoi}");
    ancien
}

/// Des octets sans période de 64, et un sceau de chacune de ces longueurs, dont la ligne commencerait au bout du fil.
fn fil_scelle(taille: usize, longueurs: impl Iterator<Item = usize>) -> (Vec<u8>, Vec<SceauLu>) {
    let fil: Vec<u8> = (0..taille).map(|i| (i % 251) as u8).collect();
    let sceau = |octets| SceauLu { sceau: SceauVague::sur("v", &fil[..octets]), debut: taille };
    let sceaux = longueurs.map(sceau).collect();
    (fil, sceaux)
}

#[test]
fn un_fil_casse_a_chaque_endroit_a_le_meme_premier_sceau_rompu() {
    // Un sceau à chaque longueur, de 1 à 200 : chaque reste de bloc et les deux formes de bourrage. Des séances qui
    // écrivent ensemble ne scellent pas dans l'ordre des longueurs, et deux sceaux peuvent avoir la même.
    let (fil, mut sceaux) = fil_scelle(200, (0..200).map(|k| k * 77 % 200 + 1).chain([1, 64, 200]));
    assert_eq!(meme_jugement(&fil, &sceaux, "intact"), None);
    for place in 0..fil.len() {
        let mut change = fil.clone();
        change[place] ^= 1;
        assert!(meme_jugement(&change, &sceaux, &format!("octet {place} changé")).is_some());
        let mut retire = fil.clone();
        retire.remove(place);
        assert!(meme_jugement(&retire, &sceaux, &format!("octet {place} retiré")).is_some());
        assert!(meme_jugement(&fil[..place], &sceaux, &format!("coupé à {place}")).is_some());
    }
    // Chaque sceau, l'un après l'autre : ses octets dépassent d'un le début de sa ligne, puis sont hors de tout, puis
    // son empreinte est celle d'un autre. Les autres tiennent, et ne sont ni rompus ni cachés par lui.
    for rang in 0..sceaux.len() {
        let juste = sceaux[rang].clone();
        sceaux[rang].debut = juste.sceau.octets as usize - 1;
        assert_eq!(meme_jugement(&fil, &sceaux, "au-delà de sa ligne"), Some(rang));
        sceaux[rang] = SceauLu { sceau: SceauVague { octets: u64::MAX, ..juste.sceau.clone() }, debut: usize::MAX };
        assert_eq!(meme_jugement(&fil, &sceaux, "hors de tout"), Some(rang));
        sceaux[rang] = SceauLu { sceau: SceauVague { empreinte: "0".repeat(64), ..juste.sceau.clone() }, ..juste };
        assert_eq!(meme_jugement(&fil, &sceaux, "une autre empreinte"), Some(rang));
        sceaux[rang] = juste;
    }
}

#[test]
fn un_vrai_fil_de_plusieurs_seances_casse_a_chaque_octet_a_le_meme_premier_sceau_rompu() {
    // Deux séances écrivent ensemble, et trois vagues scellent, l'une deux fois.
    let dir = dossier("sceaux-casses");
    let (a, b) = (Fil::seance(&dir, "humain"), Fil::seance(&dir, "humain"));
    for (fil, vague) in [(&a, "1"), (&b, "2"), (&a, "1"), (&b, "3")] {
        fil.noter_issue(&IssueVague { vague: vague.into(), issue: 7 }).unwrap();
        fil.sceller(vague).unwrap();
    }
    let chemin = dir.join(FICHIER);
    let brut = fs::read(&chemin).unwrap();
    let (_, _, intacts) = lire_octets(&chemin, &brut).unwrap();
    assert_eq!((intacts.len(), meme_jugement(&brut, &intacts, "intact")), (4, None));
    let mut rompus = 0;
    for place in 0..brut.len() {
        let mut change = brut.clone();
        change[place] ^= 1;
        // Une ligne d'une autre version arrête la lecture : aucun sceau ne se juge.
        let Ok((_, _, sceaux)) = lire_octets(&chemin, &change) else { continue };
        rompus += usize::from(meme_jugement(&change, &sceaux, &format!("octet {place}")).is_some());
    }
    assert!(rompus > brut.len() / 2, "{rompus} fils rompus sur {}", brut.len());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cent_sceaux_ne_font_passer_le_fil_qu_une_fois_au_sha_256() {
    // Un sceau couvre le fil depuis son premier octet : hachés un à un, cent sceaux font passer cinquante fois le fil.
    let (fil, mut sceaux) = fil_scelle(200_000, (1..=100).rev().map(|k| k * 2_000));
    let compter = |verifier: &dyn Fn() -> bool| {
        let avant = BLOCS.get();
        assert!(verifier());
        BLOCS.get() - avant
    };
    let entier = fil.len() / 64;
    let un_a_un = compter(&|| un_a_un(&fil, &sceaux).is_none());
    assert!(un_a_un > 50 * entier, "{un_a_un} blocs comptés, un à un : BLOCS ne compte pas chaque bloc");
    // Chaque sceau n'ajoute que sa fin bourrée : un bloc ou deux.
    let passe = compter(&|| premier_sceau_rompu(&fil, &sceaux).is_none());
    assert!(passe <= entier + 2 * sceaux.len(), "{passe} blocs pour un fil de {entier}, et {un_a_un} un à un");
    // De même quand un sceau est rompu, ici le dernier de la liste : chaque lecture de ce fil le paierait.
    sceaux[99].sceau.empreinte = "0".repeat(64);
    let rompu = compter(&|| premier_sceau_rompu(&fil, &sceaux).is_some());
    assert!(rompu <= entier + 2 * sceaux.len(), "{rompu} blocs pour un fil rompu de {entier}");
}
