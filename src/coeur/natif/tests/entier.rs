//! Ce que le mur d'une main entière (`sorte = commande`) ferme, sur une racine de papier.

use super::*;

#[test]
fn la_racine_se_ferme_sauf_le_systeme_et_ce_qui_est_ouvert() {
    let systeme = ["/bin", "/sbin", "/lib", "/lib32", "/lib64", "/libx32", "/usr", "/etc", "/dev", "/proc", "/sys"];
    assert_eq!(DU_SYSTEME[..], systeme[..], "la liste du système, en entier");
    // `/etcetera` et `/gnu` : un nom du système n'est qu'un début du premier, et l'autre n'est d'aucune liste.
    let reste = ["/etcetera", "/gnu", "/home", "/nix", "/opt", "/swap.img", "/var"];
    let racine = chemins(&[&systeme[..], &reste[..]].concat());
    assert_eq!(racine_fermee(&racine, &[]), chemins(&reste));
    // Le chemin exact, avec ou sans barre finale ; un chemin plus profond laisse son dossier fermé.
    let ouverts = chemins(&["/opt/", "/var/lib"]);
    assert_eq!(racine_fermee(&racine, &ouverts), chemins(&["/etcetera", "/gnu", "/home", "/nix", "/swap.img", "/var"]));
}
