//! Le profil d'une main qui n'est pas Claude Code (`sorte = commande`), pour ce que le binaire ne montre pas tant
//! qu'aucune main de cette sorte ne part : elle n'a ni ligne de commande, ni variable, ni modèle de Claude Code. Le
//! reste se joue par le binaire (`tests/profil_commande.rs`, `tests/porte.rs`).

use super::*;

/// Un nom de modèle de fournisseur, que le profil nomme.
const MODELE: &str = "Vendeur/Grand_Modele-1.5:libre";

/// Un profil juste de cette sorte, avec ces lignes de plus, borné comme les autres de ces essais, sa clé non lue.
fn commande(plus: &str) -> Profil {
    let conducteur = absolu("outils").join("conducteur.py");
    borne(&format!(
        "sorte = commande\nprogramme = python\nconducteur = {}\napi = https://api.exemple.test/v1\ncle = CLE_ESSAI\n\
         modele = {MODELE}\nprix = {MODELE} 0.30 1.20, autre 1 2\nplafond = 0.50\nmur = natif\n{plus}",
        conducteur.display()
    ))
}

/// Les profils que ses rôles reçoivent : la main, le relecteur, la correction, le découpeur.
fn roles(profil: &Profil) -> [Profil; 4] {
    [profil.clone(), profil.pour_le_relecteur(), profil.pour_la_correction(), profil.pour_le_decoupeur()]
}

#[test]
fn une_commande_n_a_pas_de_ligne_de_commande_meme_bornee_et_sa_cle_lue() {
    let mut profil = commande("");
    profil.fournir(environnement(LEURRE)).unwrap();
    // Sa clé est lue et ses bornes sont posées : seule sa sorte vide sa ligne de commande.
    assert_eq!(profil.fournisseur().map(|lu| lu.cle), Some(LEURRE));
    assert!(profil.dossier_de_lydite().is_some());
    let (rien, lecons) = (Demande { argv: Vec::new(), declaration: None }, absolu("lecons.md"));
    for profil in roles(&profil) {
        for (verifier, relance) in [(None, false), (Some("cargo test"), true)] {
            assert_eq!(profil.demande(&absolu("bac"), verifier, relance), rien);
            assert_eq!(profil.demande_avec(&absolu("bac"), verifier, relance, Some(&lecons)), rien);
        }
    }
}

#[test]
fn lydite_ne_pose_aucune_variable_pour_une_commande_et_sa_preuve_perd_celle_de_la_cle() {
    let mut profil = commande("");
    for cle_lue in [false, true] {
        if cle_lue {
            profil.fournir(environnement(LEURRE)).unwrap();
        }
        // Ni `ANTHROPIC_BASE_URL`, ni `ANTHROPIC_API_KEY` : la seule variable qui change est celle que `cle` nomme, et
        // elle part.
        for profil in roles(&profil) {
            assert_eq!(profil.environnement(), Some(Environnement::SansLaCle("CLE_ESSAI")), "clé lue : {cle_lue}");
            assert_eq!(profil.variable_de_la_cle(), Some("CLE_ESSAI"));
        }
    }
}

#[test]
fn aucun_modele_ni_effort_de_claude_code_ne_revient_a_un_role() {
    for profil in roles(&commande("")) {
        let modeles = [profil.modele(), profil.relance(), profil.relecteur(), profil.decoupeur()];
        assert_eq!(modeles, [Some(MODELE); 4]);
        assert_eq!((profil.effort(), profil.effort_relance()), (None, None));
    }
    // Une ligne écrite l'emporte, et ne change que son rôle.
    let profil = commande("relance = autre\n");
    assert_eq!([profil.modele(), profil.relance(), profil.relecteur()], [Some(MODELE), Some("autre"), Some(MODELE)]);
}

/// Un fichier de clés à la racine du disque, que rien ne pose ici : la règle cherche `/.env`, sans barre ni `/.`. Avec
/// l'une d'elles, le système le dirait absent, et le mur, qui ne ferme pas ce que `lecture` nomme, le laisserait voir.
#[cfg(unix)]
#[test]
fn un_fichier_de_cles_a_la_racine_se_cherche_sans_ce_qui_suit_son_nom() {
    for entree in ["/.env", "/.env/", "/.env/."] {
        let montre = |chemin: &Path| (chemin.as_os_str() == "/.env").then(|| chemin.to_path_buf());
        let refus = commande(&format!("lecture = {entree}")).sans_fichier_de_cles(None, montre).unwrap_err();
        assert!(refus.code == Code::ProfilLigneRefusee && refus.preuve.contains("shows /.env,"), "{entree} : {refus}");
    }
}
