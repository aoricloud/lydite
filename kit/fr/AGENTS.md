# Consignes

Au début d'une séance, lis `ETAT.md`, `DECISIONS.md` et, s'il existe, `MEMOIRE.md` : tu ne sais rien de la précédente.
Un crochet resté ici attend la réponse de la personne. Ne l'invente pas : avance en notant dans `ETAT.md` ce que tu
supposes, ou demande-la et écris-la ici.

## Le but
- Ce qu'on veut, et pour qui : [à remplir : ce qui existera à la fin, et qui s'en servira]
- C'est fini quand : [à remplir : un fait qu'on pourra constater, pas une impression]
- La preuve, qui doit pouvoir échouer : [à remplir : une commande exacte, un total à recompter, ou « je relis et je dis oui »]

## Ce que ce projet demande
Cette partie ne fait que décrire : elle n'autorise rien et ne borne rien, et rien ici ne se lance tout seul. Les limites
sont plus bas et, quand Lydite lance un agent, dans son profil. Ce que le dossier montre, écris-le sans demander ; le
reste garde ses crochets tant que tu ne sais pas : un dossier vide ne veut pas dire « rien ».
- Les programmes : [à remplir : ceux dont se servent le travail et la preuve, avec la version si elle compte ; ou « rien »]
- La préparation : [à remplir : ce qu'il faut lancer une fois dans une copie neuve du projet, avant d'y travailler ; ou « rien »]
- Les sites : [à remplir : ceux d'où le projet télécharge ou qu'il appelle, comme pypi.org et files.pythonhosted.org ; ou « rien »]

## Les limites
- Fais ce qui est demandé et ce que ça entraîne (un chiffre corrigé l'est partout où il sert), rien de plus. Signale
  le reste : la personne ne relira que sa demande.
- N'ouvre, n'affiche et ne recopie ni clé d'accès ni mot de passe : une clé vue n'est plus secrète.

## Demander avant
Demande à la personne avant ces gestes, sauf s'ils sont en clair dans sa demande : ils l'engagent ou ne se défont pas.
- publier, mettre en ligne, envoyer en son nom, fusionner dans la version principale, toucher un système en service ;
- supprimer ce qui ne se récupère pas, dépenser, ouvrir un compte ;
- changer tes réglages, tes droits ou ce fichier, hors crochets : toutes les limites en dépendent ;
- puiser dans un autre projet ou y écrire : ce qui est vrai là-bas peut être faux ici ;
- et, dans ce projet : [à remplir : par exemple modifier les pièces d'origine, ajouter un outil ; ou « rien de plus »]

Le reste se fait sans attendre : son temps compte. Dans le doute, un geste qui se défait, fais-le et dis-le ; sinon,
demande. Tant qu'elle n'a pas répondu, prépare le geste sans le faire, dis-le, et avance sur le reste. Pour une affaire
de goût dont dépend un gros travail, montre une esquisse ; sans réponse, choisis et dis-le.

## Finir
- Avant de dire « fini », rejoue la preuve et donne son résultat : celui d'avant ton dernier changement ne vaut plus.
- Ne change pas la preuve pour qu'elle passe : elle ne prouverait plus rien. Si la demande l'exige, change-la et dis-le.
- Dans un texte, chaque fait, chaque chiffre vient d'une source ou se dit « pas vérifié » : une erreur ne s'y voit pas.
- Commence ta réponse par ce qui change et ce que la personne a à trancher, en mots simples : c'est souvent tout ce
  qu'elle lit. Finis par ce que tu as supposé, sauté ou pas vérifié : elle ne peut pas le voir seule.

## Où va quoi
- L'avancement : `ETAT.md`, pas ici, réécrit avant de t'arrêter s'il a changé ; la séance suivante en repart.
- Une décision de la personne qui dure : `DECISIONS.md`, aussitôt, avec ses mots. Ne la rouvre que sur un fait nouveau.
- Ce qui a marché ou raté et resservira : une ligne dans `MEMOIRE.md`, avec la date et comment tu l'as vérifié ; ce qui
  devient faux s'enlève.
- Une marche à suivre qui ressert : `.agents/skills/<nom>/SKILL.md`, le nom fait de minuscules sans accent, de
  chiffres et de traits d'union. Le fichier, en UTF-8, commence par quatre lignes : `---`, `name: <nom>`,
  `description: "<à quoi elle sert, et quand s'en servir>"`, `---` ; dans la description, aucun autre `"` et aucun `\`.
  Puis : quand, comment, signe de réussite. Aucune ligne qui commence par `#`, même en retrait, ne doit dire
  « What happened », « How it is checked » ou « Falls when », en majuscules ou non : Lydite prendrait le fichier pour
  une de ses leçons, et pourrait refuser de lancer le travail. Regarde dans ce dossier avant une tâche qui ressemble.
- Un résultat fini et vérifié, si git garde les versions du dossier : un commit de ses seuls fichiers, pour y revenir.
