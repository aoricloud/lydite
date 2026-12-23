//! `lydite wait --json`, et ce que `status --json` fait quand son écriture rate : l'objet lui-même se vérifie sur le
//! binaire, dans `tests/etat_json.rs`.

use super::*;
use std::io;

/// Ce que `wait` ou `status` a écrit : sa sortie, sa sortie d'erreur, et son code.
type Dit = (String, String, ExitCode);

/// `lydite wait` sous cette forme, sans pause de grâce : `pause` est ce qui arrive pendant la première.
fn attendu(forme: Forme, dossier: &Path, pause: &mut dyn FnMut()) -> Dit {
    let (mut sortie, mut erreur) = (Vec::new(), Vec::new());
    let code = attendre_en(forme, dossier, 0, pause, &mut sortie, &mut erreur).unwrap();
    (String::from_utf8(sortie).unwrap(), String::from_utf8(erreur).unwrap(), code)
}

/// `lydite status --json`, tel qu'un programme le lit.
fn objet_de(dossier: &Path) -> Dit {
    let (mut sortie, mut erreur) = (Vec::new(), Vec::new());
    let code = rendre_avec(Forme::Json, dossier, false, None, &mut sortie, &mut erreur).unwrap();
    (String::from_utf8(sortie).unwrap(), String::from_utf8(erreur).unwrap(), code)
}

/// L'objet, une ligne finie par `\n`, sans son `read_at`, qui change d'une lecture à l'autre.
fn sans_heure(objet: &str) -> String {
    let ligne = objet.strip_suffix('\n').unwrap_or_else(|| panic!("une ligne finie : {objet:?}"));
    assert!(!ligne.contains('\n') && ligne.starts_with('{') && ligne.ends_with('}'), "un objet : {ligne}");
    let (avant, apres) = ligne.split_once(r#""read_at":""#).expect("l'heure de la lecture");
    format!("{avant}{}", apres.split_once('"').unwrap().1)
}

#[test]
fn wait_json_rend_l_objet_de_status_et_le_code_de_wait() {
    // Pendant l'attente, le lancement écrit sa vague, puis sort : menée à bout, rouge, ou mort sans sa fin.
    let cas = [("vert", PRISE, Some(0), 0), ("rouge", CLASSEE, Some(1), 1), ("mort", PRISE, None, 3)];
    for (nom, verdict_final, fin, code) in cas {
        let dits: Vec<Dit> = [Forme::Json, Forme::Texte]
            .into_iter()
            .map(|forme| {
                let dossier = dossier_d_attente(&format!("json-{nom}-{forme:?}"));
                let mut lancement = Some(tenu_par_un_lancement(&dossier));
                let dit = attendu(forme, &dossier, &mut || {
                    ecrire_au_fil(&dossier, &vague_d_une_main(verdict_final), true);
                    noter_le_lancement(&dossier, V1);
                    if let Some(code) = fin {
                        noter_la_fin(&dossier, V1, code);
                    }
                    lacher(lancement.take().unwrap(), &dossier);
                });
                if forme == Forme::Json {
                    // Le même objet que celui de `status --json` sur ce fil, et le même code ; son sceau s'y compte.
                    assert!(dit.0.contains(r#""seals":1,"#), "{nom} : {}", dit.0);
                    let (objet, _, de_status) = objet_de(&dossier);
                    assert_eq!((sans_heure(&dit.0), dit.2), (sans_heure(&objet), de_status), "{nom}");
                }
                let _ = fs::remove_dir_all(&dossier);
                dit
            })
            .collect();
        let [json, texte] = &dits[..] else { unreachable!() };
        assert_eq!((json.2, texte.2), (ExitCode::from(code), ExitCode::from(code)), "{nom}");
        assert_eq!(json.1, texte.1, "{nom} : la même sortie d'erreur que sans --json");
        assert!(!texte.0.starts_with('{'), "{nom} : le texte reste le texte : {}", texte.0);
    }
}

#[test]
fn wait_json_sans_rien_a_dire_ne_laisse_rien_sur_stdout() {
    // Un lancement refusé avant d'ouvrir sa vague, puis un dossier que personne ne tient.
    let refuse = dossier_d_attente("json-refuse");
    let mut lancement = Some(tenu_par_un_lancement(&refuse));
    let dit = attendu(Forme::Json, &refuse, &mut || lacher(lancement.take().unwrap(), &refuse));
    assert_eq!((dit.0.as_str(), dit.1.trim_end(), dit.2), ("", SANS_VAGUE, ExitCode::from(2)));
    let libre = dossier_d_attente("json-libre");
    let dit = attendu(Forme::Json, &libre, &mut || panic!("aucune pause de grâce"));
    assert_eq!((dit.0.as_str(), dit.2), ("", ExitCode::from(2)));
    assert!(dit.1.contains("there is nothing to wait for"), "{}", dit.1);
    for dossier in [refuse, libre] {
        let _ = fs::remove_dir_all(&dossier);
    }
}

/// Une sortie qui refuse toute écriture.
struct Fermee(io::ErrorKind);

impl io::Write for Fermee {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(self.0.into())
    }

    fn flush(&mut self) -> io::Result<()> {
        Err(self.0.into())
    }
}

#[test]
fn un_tube_ferme_garde_le_code_et_une_autre_ecriture_ratee_est_le_refus_6006() {
    let dossier = dossier_d_attente("json-ecriture");
    ecrire_au_fil(&dossier, &vague_qui_court(), false);
    noter_le_lancement(&dossier, V1);
    let ecrire = |quoi| rendre_avec(Forme::Json, &dossier, false, None, &mut Fermee(quoi), &mut Vec::new());
    // Le lancement est mort sans sa fin : le lecteur parti, le code reste 3.
    assert_eq!(ecrire(io::ErrorKind::BrokenPipe), Ok(ExitCode::from(3)));
    assert_eq!(ecrire(io::ErrorKind::StorageFull).unwrap_err().code, Code::EntreeSortie);
    let _ = fs::remove_dir_all(&dossier);
}

#[test]
fn deux_vagues_que_ce_processus_ouvre_a_la_suite_sont_d_un_seul_lancement() {
    // Les ids sont ceux que Lydite tire vraiment : si leur forme changeait, chaque vague ferait un lancement à elle.
    let (premiere, seconde) = (lot(), lot());
    let dossier = dossier_d_attente("json-lots");
    ecrire_au_fil(&dossier, &[ouverture(&premiere, 1, "a"), ouverture(&seconde, 1, "b")], false);
    let (objet, _, _) = objet_de(&dossier);
    assert!(objet.contains(&premiere) && objet.contains(&seconde), "{objet}");
    assert_eq!(objet.matches(r#""waves":["#).count(), 1, "{objet}");
    let _ = fs::remove_dir_all(&dossier);
}
