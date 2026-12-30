//! French wording for every label of the interface; English texts are the source.
//! Only used when the active language is French.

pub fn lookup(s: &str) -> Option<&'static str> {
    let key = s.replace('&', "");
    FR.iter().find(|(en, _)| *en == key).map(|(_, fr)| *fr)
}

static FR: &[(&str, &str)] = &[
    ("1 to 2 years", "1 à 2 ans"),
    ("1 to 6 months", "1 à 6 mois"),
    ("2 to 5 years", "2 à 5 ans"),
    ("6 months to 1 year", "6 mois à 1 an"),
    ("After", "Après"),
    ("Administrator restart was cancelled or failed", "Le redémarrage en administrateur a été annulé ou a échoué"),
    ("Available when the scan has finished.", "Disponible une fois l'analyse terminée."),
    ("Before", "Avant"),
    ("Can be reclaimed", "Récupérable"),
    ("Category", "Catégorie"),
    ("Trend", "Évolution"),
    ("Clean-up", "Nettoyage"),
    ("Collapse this branch", "Réduire cette branche"),
    ("Compared with", "Comparé à"),
    ("Copy as path", "Copier en tant que chemin"),
    ("Count of sub-folders", "Nombre de sous-dossiers"),
    ("Delete", "Supprimer"),
    ("Delete (Recycle Bin)", "Supprimer (Corbeille)"),
    ("Difference", "Différence"),
    ("Empty folder", "Dossier vide"),
    ("Expand this branch", "Développer cette branche"),
    ("File age", "Ancienneté"),
    ("Gradle cache", "Cache Gradle"),
    ("Zig build cache", "Cache de build Zig"),
    ("Zig build output", "Sortie de build Zig"),
    ("Unity Library cache", "Cache Library Unity"),
    ("Unreal Engine intermediate", "Fichiers intermédiaires Unreal Engine"),
    ("Unreal Engine cache", "Cache Unreal Engine"),
    ("uv cache", "Cache uv"),
    ("pnpm store cache", "Cache du dépôt pnpm"),
    ("pnpm cache", "Cache pnpm"),
    ("Docker WSL data", "Données Docker WSL"),
    ("Go module cache", "Cache de modules Go"),
    ("Firefox cache", "Cache Firefox"),
    ("Brave cache", "Cache Brave"),
    ("Ignore in Clean-up", "Ignorer dans Nettoyage"),
    ("Show ignored again", "Réafficher les ignorés"),
    ("Unique on disk", "Unique sur disque"),
    ("hard links", "liens physiques"),
    ("History", "Historique"),
    ("Invalid name", "Nom invalide"),
    ("Last 30 days", "30 derniers jours"),
    ("Level", "Niveau"),
    ("Asks GitHub for the latest release at most once a day (GitHub sees your IP address, as for any web request). No information about your files is sent, and nothing is downloaded or installed.", "Interroge GitHub sur la dernière version, au plus une fois par jour (GitHub voit votre adresse IP, comme pour toute requête web). Aucune information sur vos fichiers n'est envoyée, et rien n'est téléchargé ni installé."),
    ("Check for a newer version when Strata starts", "Chercher une version plus récente au démarrage de Strata"),
    ("Updates", "Mises à jour"),
    ("Skip this version", "Ignorer cette version"),
    ("Open the download page", "Ouvrir la page de téléchargement"),
    ("A newer version is available: {version} (you have {current}).", "Une version plus récente est disponible : {version} (vous avez {current})."),
    ("Strata counted {found}, more than the {used} the drive reports: files with several names (hard links, mostly in WinSxS) are probably counted once per name.", "Strata a compté {found}, plus que les {used} indiqués par le disque : les fichiers qui ont plusieurs noms (liens physiques, surtout dans WinSxS) sont probablement comptés une fois par nom."),
    ("Leave it, unless you know which old drivers to remove: the command lists them.", "Laissez-le, sauf si vous savez quels anciens pilotes supprimer : la commande les liste."),
    ("Copies of the drivers Windows can install.", "Copies des pilotes que Windows peut installer."),
    ("Driver store", "Magasin de pilotes"),
    ("Windows Disk Cleanup (Clean up system files) lists them when they can go.", "Le Nettoyage de disque Windows (Nettoyer les fichiers système) les propose quand ils peuvent être supprimés."),
    ("Temporary files of a Windows upgrade.", "Fichiers temporaires d'une mise à niveau de Windows."),
    ("Windows upgrade leftovers ($WINDOWS.~BT)", "Restes d'une mise à niveau de Windows ($WINDOWS.~BT)"),
    ("Windows Disk Cleanup (Previous Windows installation(s)) or Settings > System > Storage > Temporary files remove it; after that you cannot roll back. Strata's Clean-up view lists it too.", "Le Nettoyage de disque Windows (Installation(s) précédente(s) de Windows) ou Paramètres > Système > Stockage > Fichiers temporaires la suppriment ; ensuite, impossible de revenir en arrière. La vue Nettoyage de Strata la propose aussi."),
    ("Your previous Windows installation, kept so you can roll back after an upgrade.", "Votre installation précédente de Windows, gardée pour pouvoir revenir en arrière après une mise à niveau."),
    ("Previous Windows installation (Windows.old)", "Installation précédente de Windows (Windows.old)"),
    ("Leave it: removing files from it breaks repair and uninstall of programs.", "Laissez-le : en supprimer des fichiers empêche de réparer et de désinstaller des programmes."),
    ("The installation packages Windows keeps so programs can be repaired, updated and uninstalled.", "Les paquets d'installation que Windows garde pour réparer, mettre à jour et désinstaller les programmes."),
    ("Installer cache (Windows\\Installer)", "Cache de l'installeur (Windows\\Installer)"),
    ("Windows Disk Cleanup removes what is no longer needed (Clean up system files > Windows Update Cleanup).", "Le Nettoyage de disque Windows supprime ce qui n'est plus nécessaire (Nettoyer les fichiers système > Nettoyage de Windows Update)."),
    ("Windows Update's download cache.", "Le cache de téléchargement de Windows Update."),
    ("Never delete it by hand. The first command shows its real size; the second removes superseded updates. Run these as administrator.", "Ne le supprimez jamais à la main. La première commande montre sa taille réelle ; la seconde supprime les mises à jour remplacées. Exécutez-les en administrateur."),
    ("The files Windows needs to repair and update itself. File Explorer and Strata overstate its size, because many files are hard links shared with other Windows folders.", "Les fichiers dont Windows a besoin pour se réparer et se mettre à jour. L'Explorateur et Strata surestiment sa taille, car beaucoup de fichiers sont des liens physiques partagés avec d'autres dossiers de Windows."),
    ("Windows component store (WinSxS)", "Magasin de composants Windows (WinSxS)"),
    ("Empty it from here: this cannot be undone.", "Videz-la depuis ici : action irréversible."),
    ("Files you deleted, kept until the bin is emptied (all drives together).", "Les fichiers que vous avez supprimés, gardés jusqu'à ce que la Corbeille soit vidée (tous les lecteurs ensemble)."),
    ("Limit the space it may use (System Properties > System Protection > Configure). Lowering the limit can delete existing restore points. Run these as administrator.", "Limitez l'espace qu'il peut utiliser (Propriétés système > Protection du système > Configurer). Baisser la limite peut supprimer des points de restauration existants. Exécutez ces commandes en administrateur."),
    ("System Volume Information holds restore points and shadow copies, the history Windows keeps to roll back. Only an administrator can read it, so Strata often cannot size it.", "System Volume Information contient les points de restauration et les clichés instantanés, l'historique que Windows garde pour revenir en arrière. Seul un administrateur peut le lire : Strata ne peut donc souvent pas en mesurer la taille."),
    ("Restore points and shadow copies", "Points de restauration et clichés instantanés"),
    ("Best left alone: Windows sizes these files itself, and without a page file no crash dump can be written.", "Mieux vaut n'y pas toucher : Windows règle leur taille lui-même, et sans fichier d'échange aucun vidage mémoire ne peut être écrit."),
    ("Windows' overflow memory on disk. It is also where a crash dump is written.", "La mémoire de débordement de Windows sur le disque. C'est aussi là qu'est écrit un vidage mémoire en cas de plantage."),
    ("Paging files (pagefile.sys, swapfile.sys)", "Fichiers d'échange (pagefile.sys, swapfile.sys)"),
    ("Turn hibernation off to delete it, or keep a smaller file that only supports fast start-up. Run these in a Command Prompt or PowerShell opened as administrator.", "Désactivez l'hibernation pour le supprimer, ou gardez un fichier plus petit qui ne sert qu'au démarrage rapide. Exécutez ces commandes dans une invite de commandes ou PowerShell ouvert en administrateur."),
    ("Holds the memory content when the PC hibernates, and is used by fast start-up. Its size depends on the amount of RAM.", "Contient le contenu de la mémoire quand le PC passe en hibernation, et sert au démarrage rapide. Sa taille dépend de la quantité de RAM."),
    ("Hibernation file (hiberfil.sys)", "Fichier d'hibernation (hiberfil.sys)"),
    ("See what takes space outside your folders.", "Voir ce qui prend de la place en dehors de vos dossiers."),
    ("What is this?", "Qu'est-ce que c'est ?"),
    ("Copy", "Copier"),
    ("Not found in this scan:", "Non trouvé dans cette analyse :"),
    ("Not readable without administrator rights", "Illisible sans droits d'administrateur"),
    ("Not seen: the file system's own bookkeeping, restore points and shadow copies, and anything that could not be read.", "Non vu : la comptabilité interne du système de fichiers, les points de restauration et clichés instantanés, et tout ce qui n'a pas pu être lu."),
    ("The drive reports {used} in use; Strata found {found}; about {gap} was not seen.", "Le disque indique {used} utilisés ; Strata en a trouvé {found} ; environ {gap} n'ont pas été vus."),
    ("Scan a whole drive (for example C:\\) to see everything; only what lies inside the scanned folder is listed.", "Analysez un lecteur entier (par exemple C:\\) pour tout voir ; seul ce qui se trouve dans le dossier analysé est listé."),
    ("Windows system files that are easy to overlook, and how to reduce them. Strata deletes nothing here.", "Fichiers système de Windows faciles à oublier, et comment les réduire. Strata ne supprime rien ici."),
    ("Windows' own big files and folders that are easy to overlook, with how to reduce them.", "Les gros fichiers et dossiers de Windows lui-même, faciles à oublier, et comment les réduire."),
    ("System space", "Espace système"),
    ("All users", "Tous les utilisateurs"),
    ("App data", "Données d'applications"),
    ("Desktop", "Bureau"),
    ("Downloads", "Téléchargements"),
    ("Your user folder", "Votre dossier utilisateur"),
    ("Common folders", "Dossiers courants"),
    ("items", "éléments"),
    ("Emptying the Recycle Bin...", "Vidage de la Corbeille..."),
    ("The Recycle Bin could not be emptied", "La Corbeille n'a pas pu être vidée"),
    ("Recycle Bin emptied", "Corbeille vidée"),
    ("This empties the whole Recycle Bin, including what was not deleted with Strata. It cannot be undone.", "Cela vide toute la Corbeille, y compris ce qui n'a pas été supprimé avec Strata. Action irréversible."),
    ("The space is only freed once the Recycle Bin is emptied.", "L'espace n'est libéré qu'une fois la Corbeille vidée."),
    ("Free the space of what was moved to the Recycle Bin.", "Libère l'espace de ce qui a été déplacé dans la Corbeille."),
    ("Empty the Recycle Bin", "Vider la Corbeille"),
    ("Copied", "Copié"),
    ("Copy the version, Windows build and graphics driver to paste into a bug report.", "Copie la version, la build de Windows et le pilote graphique à coller dans un rapport de bug."),
    ("Copy diagnostics", "Copier le diagnostic"),
    ("Please check that it holds nothing private before attaching it to a bug report.", "Vérifiez qu'il ne contient rien de privé avant de le joindre à un rapport de bug."),
    ("A report was saved in", "Un rapport a été enregistré dans"),
    ("Strata stopped unexpectedly.", "Strata s'est arrêté de façon inattendue."),
    ("Details were saved in", "Les détails ont été enregistrés dans"),
    ("The command-line mode needs no window: strata --cli PATH", "Le mode ligne de commande n'a pas besoin de fenêtre : strata --cli CHEMIN"),
    ("OpenGL, DirectX and CPU software rendering all failed to open a window on this session. Update the graphics driver, try running Strata locally on the machine's console, or use the command-line mode.", "Les rendus OpenGL, DirectX et logiciel CPU ont tous échoué à ouvrir une fenêtre dans cette session. Mettez à jour le pilote graphique, essayez de lancer Strata directement sur la console de la machine ou utilisez le mode ligne de commande."),
    ("Strata could not open its window.", "Strata n'a pas pu ouvrir sa fenêtre."),
    ("Warn when not running as administrator", "Prévenir si Strata n'est pas lancé en administrateur"),
    ("You can turn this reminder back on in Options.", "Vous pouvez réactiver ce rappel dans les Options."),
    ("Don't show again", "Ne plus afficher"),
    ("Some folders (other users' profiles, System Volume Information, parts of Windows) cannot be read, so sizes can be lower than what the drive really holds. Administrator mode also allows the fast NTFS scan.", "Certains dossiers (profils des autres utilisateurs, System Volume Information, une partie de Windows) ne peuvent pas être lus : les tailles peuvent être inférieures à l'espace réellement occupé. Le mode administrateur permet aussi l'analyse NTFS rapide."),
    ("Strata is running without administrator rights.", "Strata s'exécute sans droits d'administrateur."),
    ("Show the folders", "Voir les dossiers"),
    ("The drive reports {used} in use, but only {found} was found.", "Le disque indique {used} utilisés, mais seulement {found} ont été trouvés."),
    ("This result may be incomplete: Strata is not running as administrator.", "Ce résultat peut être incomplet : Strata ne s'exécute pas en administrateur."),
    ("For Windows Update files and system logs, which Strata does not delete itself.", "Pour les fichiers de Windows Update et les journaux système, que Strata ne supprime pas lui-même."),
    ("Windows storage settings", "Paramètres de stockage Windows"),
    ("Windows Disk Cleanup", "Nettoyage de disque Windows"),
    ("Large file, not modified for over a year", "Gros fichier, non modifié depuis plus d'un an"),
    ("Stop", "Arrêter"),
    ("Deleting...", "Suppression..."),
    ("Deleted", "Supprimé"),
    ("Moved to the Recycle Bin", "Déplacé dans la Corbeille"),
    ("Moved to the Recycle Bin: the space is only freed once it is emptied.", "Déplacé dans la Corbeille : l'espace n'est libéré qu'une fois la Corbeille vidée."),
    ("This cannot be undone. The space is freed immediately.", "Action irréversible. L'espace est libéré immédiatement."),
    ("Delete permanently (skip the Recycle Bin)", "Supprimer définitivement (sans passer par la Corbeille)"),
    ("Delete permanently", "Supprimer définitivement"),
    ("Tick the folders to delete. Nothing is removed without confirmation.", "Cochez les dossiers à supprimer. Rien n'est supprimé sans confirmation."),
    ("Delete ticked", "Supprimer les cochés"),
    ("Untick all", "Tout décocher"),
    ("Tick the safe ones", "Cocher ce qui est sûr"),
    ("Path", "Chemin"),
    ("Edge cache", "Cache d'Edge"),
    ("Chrome cache", "Cache de Chrome"),
    ("Maven repository cache", "Cache du dépôt Maven"),
    ("Cargo registry cache", "Cache du registre Cargo"),
    ("npm cache", "Cache npm"),
    ("Yarn cache", "Cache Yarn"),
    ("pip cache", "Cache pip"),
    ("Internet cache", "Cache Internet"),
    ("Crash dumps", "Vidages sur incident"),
    ("Windows error reports", "Rapports d'erreurs Windows"),
    ("Windows Update downloads", "Téléchargements de Windows Update"),
    ("Windows temporary files", "Fichiers temporaires de Windows"),
    ("Temporary files", "Fichiers temporaires"),
    ("Terraform providers cache", "Cache des fournisseurs Terraform"),
    ("Python virtual environment", "Environnement virtuel Python"),
    ("Visual Studio cache", "Cache Visual Studio"),
    (".NET build output", "Sortie de compilation .NET"),
    ("JavaScript build output", "Sortie de build JavaScript"),
    ("Angular cache", "Cache Angular"),
    ("SvelteKit build cache", "Cache de build SvelteKit"),
    ("Nuxt build cache", "Cache de build Nuxt"),
    ("Gradle build output", "Sortie de compilation Gradle"),
    ("tox environments", "Environnements tox"),
    ("Ruff cache", "Cache Ruff"),
    ("Safety", "Sécurité"),
    ("Check first", "À vérifier"),
    ("Safe", "Sûr"),
    ("Fast NTFS (admin)", "NTFS rapide (admin)"),
    ("Display", "Affichage"),
    ("Restore", "Rétablir"),
    ("Rescan now", "Réanalyser maintenant"),
    ("These folders are left out of the results. Restore one to see it again after the next scan.", "Ces dossiers sont laissés de côté dans les résultats. Rétablissez-en un pour le revoir après la prochaine analyse."),
    ("The list changed.", "La liste a changé."),
    ("bring it back in Options > Excluded folders", "à rétablir dans Options > Dossiers exclus"),
    ("Show the excluded folders (Options)", "Afficher les dossiers exclus (Options)"),
    ("Duplicates", "Doublons"),
    ("Choose the folder or drive to analyze (Ctrl+O).", "Choisir le dossier ou le lecteur à analyser (Ctrl+O)."),
    ("Recent folders", "Dossiers récents"),
    ("Scan again one of the folders analyzed recently.", "Analyser à nouveau l'un des dossiers récemment analysés."),
    ("Stop the running scan and keep what was found.", "Arrêter l'analyse en cours en gardant ce qui a été trouvé."),
    ("Scan the current folder again (F5).", "Analyser à nouveau le dossier courant (F5)."),
    ("Open another Strata window (Ctrl+Shift+N).", "Ouvrir une autre fenêtre Strata (Ctrl+Maj+N)."),
    ("Sort by the size of files and folders (Ctrl+1).", "Trier par taille des fichiers et des dossiers (Ctrl+1)."),
    ("Sort by the space really used on disk (Ctrl+2).", "Trier par espace réellement occupé sur le disque (Ctrl+2)."),
    ("Sort by the number of files (Ctrl+4).", "Trier par nombre de fichiers (Ctrl+4)."),
    ("Sort by the share each item takes of its parent (Ctrl+3).", "Trier par part de chaque élément dans son dossier parent (Ctrl+3)."),
    ("Pick the unit (KB, MB, GB...) that fits each size.", "Choisir l'unité (Ko, Mo, Go...) adaptée à chaque taille."),
    ("Go up one level: select the parent of the selected folder (in the map and chart: show the parent). At the top of the tree, scan the folder above (Alt+Up).", "Monter d'un niveau : sélectionner le parent du dossier sélectionné (dans la carte et le graphique : afficher le parent). En haut de l'arborescence, analyser le dossier au-dessus (Alt+Haut)."),
    ("Show the selected item in Windows Explorer.", "Afficher l'élément sélectionné dans l'Explorateur Windows."),
    ("Hide the selected folder from the results. It is listed under Options > Excluded folders, where you can bring it back (Ctrl+Shift+X).", "Masquer le dossier sélectionné des résultats. Il reste listé dans Options > Dossiers exclus, où vous pouvez le rétablir (Ctrl+Maj+X)."),
    ("Scan only the selected folder again and update its totals.", "Réanalyser uniquement le dossier sélectionné et mettre ses totaux à jour."),
    ("Open the tree down to a chosen level.", "Déployer l'arborescence jusqu'à un niveau choisi."),
    ("Create a folder inside the selected folder.", "Créer un dossier dans le dossier sélectionné."),
    ("Relaunch Strata with administrator rights to read protected folders.", "Relancer Strata avec les droits d'administrateur pour lire les dossiers protégés."),
    ("Save the results as CSV, HTML or JSON.", "Enregistrer les résultats en CSV, HTML ou JSON."),
    ("Tree", "Arborescence"),
    ("Folders and files as an expandable table.", "Dossiers et fichiers dans un tableau déployable."),
    ("Treemap", "Carte"),
    ("Full-size proportional map of the selected folder.", "Carte proportionnelle plein écran du dossier sélectionné."),
    ("Chart", "Graphique"),
    ("Pie chart of the biggest items of the selected folder.", "Graphique en secteurs des plus gros éléments du dossier sélectionné."),
    ("File types", "Types de fichiers"),
    ("Space used by each file extension and category.", "Espace utilisé par chaque extension et chaque catégorie de fichiers."),
    ("Top 100 files", "100 plus gros fichiers"),
    ("The 100 biggest files.", "Les 100 plus gros fichiers."),
    ("Oldest files", "Fichiers anciens"),
    ("The files that were not modified for the longest time.", "Les fichiers qui n'ont pas été modifiés depuis le plus longtemps."),
    ("Find identical files and see what deleting the extra copies would free.", "Trouver les fichiers identiques et voir ce que libérerait la suppression des copies en trop."),
    ("Folders that can usually be deleted safely (build output, caches...) and empty folders.", "Dossiers que l'on peut en général supprimer sans risque (résultats de compilation, caches...) et dossiers vides."),
    ("How much space was last modified in each age range.", "Espace occupé selon la date de dernière modification."),
    ("Show only files matching a name, size, date or type.", "Afficher seulement les fichiers correspondant à un nom, une taille, une date ou un type."),
    ("Remove the filter and show everything again.", "Supprimer le filtre et tout afficher à nouveau."),
    ("Do not list folders that hold no data.", "Ne pas lister les dossiers qui ne contiennent aucune donnée."),
    ("Jump to the next item whose name contains some text (Ctrl+F).", "Aller à l'élément suivant dont le nom contient un texte (Ctrl+F)."),
    ("What grew or vanished since an earlier scan of this folder.", "Ce qui a grossi ou disparu depuis une analyse précédente de ce dossier."),
    ("Compare with a snapshot file saved earlier.", "Comparer avec un fichier d'instantané enregistré plus tôt."),
    ("Save the current results as a snapshot file.", "Enregistrer les résultats actuels dans un fichier d'instantané."),
    ("Read the NTFS file table directly: much faster on a whole drive, needs administrator rights.", "Lire directement la table des fichiers NTFS : bien plus rapide sur un lecteur entier, demande les droits d'administrateur."),
    ("Show the Files, Folders and Last Modified columns.", "Afficher les colonnes Fichiers, Dossiers et Dernière modification."),
    ("Choose which columns the tree shows.", "Choisir les colonnes affichées par l'arborescence."),
    ("Number of decimals in sizes.", "Nombre de décimales dans les tailles."),
    ("Show or hide the map under or beside the tree.", "Afficher ou masquer la carte sous ou à côté de l'arborescence."),
    ("Open every folder of the tree (Ctrl+E).", "Déployer tous les dossiers de l'arborescence (Ctrl+E)."),
    ("Dock the map under the tree.", "Placer la carte sous l'arborescence."),
    ("Dock the map beside the tree.", "Placer la carte à côté de l'arborescence."),
    ("How many folder levels the map draws.", "Nombre de niveaux de dossiers dessinés par la carte."),
    ("Colour files by type or by folder level.", "Colorer les fichiers par type ou par niveau de dossier."),
    ("Level 1", "Niveau 1"),
    ("Open the tree down to level 1.", "Déployer l'arborescence jusqu'au niveau 1."),
    ("Level 2", "Niveau 2"),
    ("Open the tree down to level 2.", "Déployer l'arborescence jusqu'au niveau 2."),
    ("Level 3", "Niveau 3"),
    ("Open the tree down to level 3.", "Déployer l'arborescence jusqu'au niveau 3."),
    ("Change the language of Strata.", "Changer la langue de Strata."),
    ("Light or dark appearance.", "Apparence claire ou sombre."),
    ("All settings, including the excluded folders.", "Tous les réglages, dont les dossiers exclus."),
    ("Version and information about Strata.", "Version et informations sur Strata."),
    ("Double-click to show only these files", "Double-cliquez pour n'afficher que ces fichiers"),
    ("Map colors", "Couleurs de la carte"),
    ("By file type", "Par type de fichier"),
    ("By folder level", "Par niveau de dossier"),
    ("Documents", "Documents"),
    ("Images", "Images"),
    ("Video", "Vidéo"),
    ("Audio", "Audio"),
    ("Archives", "Archives"),
    ("Code", "Code"),
    ("Executables", "Exécutables"),
    ("Other", "Autres"),
    ("More than 5 years", "Plus de 5 ans"),
    ("New folder", "Nouveau dossier"),
    ("Next.js build cache", "Cache de build Next.js"),
    ("No earlier scan of this folder to compare with yet. Scan it again later, or use Compare with snapshot.", "Aucune analyse antérieure de ce dossier. Relancez l'analyse plus tard ou utilisez « Comparer avec un instantané »."),
    ("Node.js dependencies", "Dépendances Node.js"),
    ("NuGet cache", "Cache NuGet"),
    ("OK", "OK"),
    ("Open in Terminal", "Ouvrir dans le Terminal"),
    ("Parcel cache", "Cache Parcel"),
    ("Previous Windows installation", "Ancienne installation de Windows"),
    ("Python bytecode cache", "Cache bytecode Python"),
    ("Recent", "Récents"),
    ("Recycle Bin", "Corbeille"),
    ("Rename", "Renommer"),
    ("Rescan Folder", "Réanalyser le dossier"),
    ("Restart as Administrator", "Redémarrer en administrateur"),
    ("Rust build output", "Sortie de compilation Rust"),
    ("Select a folder, then delete it. Nothing is removed without confirmation.", "Sélectionnez un dossier puis supprimez-le. Rien n'est supprimé sans confirmation."),
    ("Size by last modification", "Taille selon la dernière modification"),
    ("Snapshot saved", "Instantané enregistré"),
    ("Windows properties", "Propriétés Windows"),
    ("Windows upgrade leftovers", "Restes de mise à niveau Windows"),
    ("Candidates by size while the scan runs; hashing starts when it ends.", "Candidats par taille pendant l'analyse ; le calcul des empreintes démarre à la fin."),
    ("Find duplicates", "Rechercher les doublons"),
    ("Groups files by size, then by a partial hash, then by a full BLAKE3 hash.", "Regroupe les fichiers par taille, puis par empreinte partielle, puis par empreinte BLAKE3 complète."),
    ("Keep one copy of each, delete the rest", "Garder une copie de chaque, supprimer le reste"),
    ("Minimum size", "Taille minimale"),
    ("copies", "copies"),
    ("duplicate groups", "groupes de doublons"),
    ("files hashed", "fichiers traités"),
    ("wasted", "gaspillés"),
    ("Excluded folders", "Dossiers exclus"),
    ("Expand all", "Tout développer"),
    ("Export failed", "Échec de l'exportation"),
    ("Exported", "Exporté"),
    ("Fast NTFS scan (admin)", "Analyse NTFS rapide (admin)"),
    ("Fast NTFS scan failed", "Échec de l'analyse NTFS rapide"),
    ("Fast NTFS scan is only available on Windows; using the regular scan", "L'analyse NTFS rapide n'est disponible que sous Windows ; l'analyse normale est utilisée"),
    ("Fast NTFS scan needs a whole drive (C:, D:...); using the regular scan", "L'analyse NTFS rapide demande un lecteur entier (C:, D:...) ; l'analyse normale est utilisée"),
    ("Fast NTFS scan needs administrator rights; using the regular scan", "L'analyse NTFS rapide demande les droits administrateur ; l'analyse normale est utilisée"),
    ("Using the regular scan.", "L'analyse normale est utilisée."),
    ("The scan stopped on an internal error; scan again with F5", "L'analyse s'est arrêtée sur une erreur interne ; relancez-la avec F5"),
    ("The duplicate search stopped on an internal error; start it again", "La recherche de doublons s'est arrêtée sur une erreur interne ; relancez-la"),
    ("Light", "Clair"),
    ("Max", "Max"),
    ("Min", "Min"),
    ("Nothing to show", "Rien à afficher"),
    ("Path to scan", "Chemin à analyser"),
    ("Pick a drive or type a path, then press Scan.", "Choisissez un lecteur ou saisissez un chemin, puis lancez l'analyse."),
    ("Ready", "Prêt"),
    ("Scan a folder first.", "Analysez d'abord un dossier."),
    ("Scan cancelled", "Analyse annulée"),
    ("Scan complete", "Analyse terminée"),
    ("Scan errors", "Erreurs d'analyse"),
    ("Scan stopped", "Analyse arrêtée"),
    ("Scanning", "Analyse en cours"),
    ("Types", "Types"),
    ("Views", "Affichages"),
    ("of", "de"),
    ("on disk", "sur disque"),
    ("partial", "partiel"),
    ("text or *.jpg", "texte ou *.jpg"),
    ("free", "libres"),
    ("Show in tree", "Afficher dans l'arborescence"),
    ("Size over time", "Taille au fil du temps"),
    ("Dismiss", "Ignorer"),
    ("folders could not be read (access denied).", "dossiers n'ont pas pu être lus (accès refusé)."),
    ("Snapshot no longer available", "Instantané plus disponible"),
    ("earlier scan", "analyse précédente"),
    ("Compare with", "Comparer avec"),
    ("Folder not found", "Dossier introuvable"),
    ("protected folder", "dossier protégé"),
    ("Folder", "Dossier"),
    ("Link / junction", "Lien / point de jonction"),
    ("CSV...", "CSV..."),
    ("HTML report...", "Rapport HTML..."),
    ("JSON...", "JSON..."),
    ("Close", "Fermer"),
    ("Proportional map", "Carte proportionnelle"),
    ("Free space", "Espace libre"),
    ("Level of detail", "Niveau de détail"),
    ("Map at the bottom", "Carte en bas"),
    ("Map on the right", "Carte à droite"),
    ("Show free space on the drive", "Afficher l'espace libre sur le lecteur"),
    ("Show hierarchy", "Afficher la hiérarchie"),
    ("Show labels", "Afficher les étiquettes"),
    ("Show legend", "Afficher la légende"),
    ("Show unique files", "Afficher les fichiers uniques"),
    ("Configure columns", "Configurer les colonnes"),
    ("Decimals", "Décimales"),
    ("Clear filter", "Effacer le filtre"),
    ("Find in tree", "Chercher"),
    ("Hide empty folders", "Masquer les dossiers vides"),
    ("No match", "Aucun résultat"),
    ("Always start as administrator", "Toujours démarrer en tant qu'administrateur"),
    ("Excluded", "Exclus"),
    ("Changes", "Changements"),
    ("Compare...", "Comparer..."),
    ("Snapshot...", "Instantané..."),
    ("Copy paths", "Copier les chemins"),
    ("item selected", "élément sélectionné"),
    ("items selected", "éléments sélectionnés"),
    ("Open in Explorer", "Ouvrir dans l'Explorateur"),
    ("Copy path", "Copier le chemin"),
    ("Analyze with Strata", "Analyser avec Strata"),
    ("Show in the Explorer context menu", "Afficher dans le menu contextuel de l'Explorateur"),
    (" Bytes per Cluster", " octets par cluster"),
    ("% of Parent", "% du parent"),
    ("% of Parent (Allocated)", "% du parent (alloué)"),
    ("(none)", "(aucun)"),
    ("About", "À propos"),
    ("About Strata", "À propos de Strata"),
    ("Add new", "Ajouter"),
    ("Allocated", "Alloué"),
    ("Allocated Space", "Espace alloué"),
    ("Apply", "Appliquer"),
    ("Attributes", "Attributs"),
    ("Automatic Units", "Unités automatiques"),
    ("Cancel", "Annuler"),
    ("Clear", "Effacer"),
    ("Columns", "Colonnes"),
    ("Dark", "Sombre"),
    ("Detect automatically", "Détecter automatiquement"),
    ("Disk space analyzer", "Analyseur d'espace disque"),
    ("Drive", "Lecteur"),
    ("Errors", "Erreurs"),
    ("Exclude", "Exclure"),
    ("Expand", "Développer"),
    ("Export", "Exporter"),
    ("File Count", "Nombre de fichiers"),
    ("Files", "Fichiers"),
    ("Filter", "Filtre"),
    ("Folders", "Dossiers"),
    ("Free Space", "Espace libre"),
    ("Language", "Langue"),
    ("Last Modified", "Dernière modification"),
    ("Live treemap, scan history, clean-up tools.", "Carte proportionnelle en direct, historique des analyses, outils de nettoyage."),
    ("Name", "Nom"),
    ("Open", "Ouvrir"),
    ("Open Location", "Ouvrir l'emplacement"),
    ("Options", "Options"),
    ("Parent Folder", "Dossier parent"),
    ("Percent", "Pourcentage"),
    ("Properties", "Propriétés"),
    ("Refresh", "Actualiser"),
    ("Scan", "Analyser"),
    ("Show Details", "Afficher les détails"),
    ("Size", "Taille"),
    ("Stop Scan", "Arrêter l'analyse"),
    ("Style", "Style"),
    ("Type", "Type"),
    ("Unit", "Unité"),
    ("Values in Byte", "Valeurs en octets"),
    ("Values in KB", "Valeurs en Ko"),
    ("Values in MB", "Valeurs en Mo"),
    ("Values in GB", "Valeurs en Go"),
    ("Values in TB", "Valeurs en To"),
    ("Version", "Version"),
    ("Written in Rust with egui.", "Écrit en Rust avec egui."),
    ("[%d Files]", "[%d fichiers]"),
    ("File", "Fichier"),
    ("Home", "Accueil"),
    ("View", "Affichage"),
    ("Help", "Aide"),
    ("Mode", "Mode"),
    ("Tools", "Outils"),
    ("Folder Operations", "Opérations sur les dossiers"),
    ("Select Directory", "Choisir un dossier"),
    ("New window", "Nouvelle fenêtre"),
    ("Show the Files, Folders and Last modified columns", "Afficher les colonnes Fichiers, Dossiers et Dernière modification"),
    ("Sizes in GB", "Tailles en Go"),
    ("Sizes in KB", "Tailles en Ko"),
    ("Sizes in MB", "Tailles en Mo"),
    ("Sizes in TB", "Tailles en To"),
    ("Sizes in bytes", "Tailles en octets"),
    ("changed folders", "dossiers modifiés"),
    ("deleted", "supprimé"),
    ("folders", "dossiers"),
    ("grew", "augmenté"),
    ("last scan", "dernière analyse"),
    ("mypy cache", "Cache mypy"),
    ("new", "nouveau"),
    ("pytest cache", "Cache pytest"),
    ("shrank", "diminué"),
    ("Deleted files", "Fichiers supprimés"),
    ("Files deleted from a drive that the file system still describes, with a copy of them to another drive.", "Fichiers supprimés d'un disque que le système de fichiers décrit encore, avec une copie vers un autre disque."),
    ("Files deleted from the drive that its file system still describes, and the state of their data. Strata writes nothing to the drive: recovering copies the ticked files to a folder on another drive.", "Fichiers supprimés du disque que son système de fichiers décrit encore, et état de leurs données. Strata n'écrit rien sur le disque : la récupération copie les fichiers cochés vers un dossier d'un autre disque."),
    ("On a solid-state drive, deleted data is erased within seconds (TRIM). Stop using the drive now to keep a chance of recovering anything.", "Sur un disque à mémoire flash (SSD), les données supprimées sont effacées en quelques secondes (TRIM). Cessez d'utiliser le disque dès maintenant pour garder une chance de récupérer quelque chose."),
    ("deleted files found", "fichiers supprimés trouvés"),
    ("records read", "enregistrements lus"),
    ("Search again", "Relancer la recherche"),
    ("Search deleted files", "Rechercher les fichiers supprimés"),
    ("Deleted files can only be listed on Windows.", "Les fichiers supprimés ne peuvent être listés que sous Windows."),
    ("Choose a whole drive (C:, D:...).", "Choisissez un disque entier (C:, D:...)."),
    ("Listing deleted files needs administrator rights.", "Lister les fichiers supprimés demande des droits d'administrateur."),
    ("The deleted files of this drive could not be read", "Les fichiers supprimés de ce disque n'ont pas pu être lus"),
    ("Deleted files: {count} ({size} of data) in {time}.", "Fichiers supprimés : {count} ({size} de données) en {time}."),
    ("No deleted file is described on this drive.", "Aucun fichier supprimé n'est décrit sur ce disque."),
    ("Only the first {count} deleted files are listed; the drive holds more.", "Seuls les {count} premiers fichiers supprimés sont listés ; le disque en contient davantage."),
    ("Cancelled: the drive was not read to its end.", "Annulé : le disque n'a pas été lu jusqu'au bout."),
    ("The states come from the allocation bitmap of the drive.", "Les états viennent du bitmap d'allocation du disque."),
    ("The allocation bitmap could not be read: the states of the data are unknown.", "Le bitmap d'allocation n'a pas pu être lu : l'état des données est inconnu."),
    ("Part of the path", "Une partie du chemin"),
    ("Tick all", "Tout cocher"),
    ("file ticked", "fichier coché"),
    ("files ticked", "fichiers cochés"),
    ("Copy to another drive...", "Copier vers un autre disque..."),
    ("Data", "Données"),
    ("still there", "toujours là"),
    ("partly reused", "partiellement réutilisé"),
    ("reused", "réutilisé"),
    ("unknown", "inconnu"),
    ("Copying {done} / {total} files ({bytes})...", "Copie de {done} / {total} fichiers ({bytes})..."),
    ("One file ({size}) copied to {dest}.", "Un fichier ({size}) copié vers {dest}."),
    ("{count} files ({size}) copied to {dest}.", "{count} fichiers ({size}) copiés vers {dest}."),
    ("{count} came out as zeros: erased by the drive, or overwritten.", "{count} sont sortis comme des zéros : effacés par le disque ou écrasés."),
    ("{count} had been reused by another file: nothing was copied.", "{count} avaient été réutilisés par un autre fichier : rien n'a été copié."),
    ("{count} could not be copied.", "{count} n'ont pas pu être copiés."),
    ("Cancelled: the files copied so far are kept.", "Annulé : les fichiers déjà copiés sont conservés."),
    ("zeros", "zéros"),
    ("Open the folder", "Ouvrir le dossier"),
    ("Choose a folder on another drive: recovering onto the drive being read could overwrite the very files to recover.", "Choisissez un dossier sur un autre disque : récupérer sur le disque en cours de lecture risque d'écraser les fichiers à récupérer."),
    ("the record was reused by another file", "l'enregistrement a été réutilisé par un autre fichier"),
    ("unreadable:", "illisible :"),
    ("cannot write:", "écriture impossible :"),
    ("cancelled", "annulé"),
    ("The recovery stopped on an internal error; start it again.", "La récupération s'est arrêtée sur une erreur interne ; relancez-la."),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_keys_are_unique() {
        let mut keys: Vec<&str> = FR.iter().map(|(en, _)| *en).collect();
        keys.sort_unstable();
        assert!(keys.windows(2).all(|w| w[0] != w[1]), "duplicate English key");
    }

    #[test]
    fn lookup_ignores_accelerators() {
        assert_eq!(lookup("&Rename"), Some("Renommer"));
        assert_eq!(lookup("nope"), None);
    }
}

#[cfg(test)]
mod audit {
    use super::*;

    /// Every `.rs` under `src`, as `(file name, text)`, the table itself aside.
    fn sources() -> Vec<(String, String)> {
        let mut out = Vec::new();
        let mut stack = vec![std::path::PathBuf::from("src")];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") && p.file_name().and_then(|n| n.to_str()) != Some("i18n_fr.rs") {
                    out.push((p.display().to_string(), std::fs::read_to_string(&p).unwrap()));
                }
            }
        }
        out
    }

    /// The text between the quotes of a line (`"a", "b"` gives `a` and `b`), with its escapes resolved.
    fn quoted(line: &str) -> Vec<String> {
        line.split('"').enumerate().filter(|(i, _)| i % 2 == 1).map(|(_, x)| x.replace("\\\\", "\\").replace("\\\"", "\"")).collect()
    }

    /// The parts of a format literal around its `{...}`: `"Level {n} of {total}"` gives `["Level ", " of ", ""]`.
    fn pieces(format: &str) -> Vec<&str> {
        let (mut out, mut rest) = (Vec::new(), format);
        while let Some(i) = rest.find('{') {
            let Some(j) = rest[i..].find('}') else { break };
            out.push(&rest[..i]);
            rest = &rest[i + j + 1..];
        }
        out.push(rest);
        out
    }

    /// Does the literal `l` show the key: is it the key once accelerators are removed, or one of its
    /// formats filled in (`"Level {n}"` shows "Level 1")?
    fn shows(l: &str, key: &str) -> bool {
        if crate::i18n::strip_accel(l) == key {
            return true;
        }
        let p = pieces(l);
        if p.len() == 1 || p.iter().map(|s| s.len()).sum::<usize>() < 4 {
            return false;
        }
        let mut rest = key.strip_prefix(p[0]).unwrap_or("");
        for mid in &p[1..p.len() - 1] {
            match rest.find(mid) {
                Some(i) => rest = &rest[i + mid.len()..],
                None => return false,
            }
        }
        p.last().is_some_and(|last| last.is_empty() || rest.ends_with(last))
    }

    /// The lines of a file before its test module (tests speak English freely).
    fn production(text: &str) -> Vec<&str> {
        let lines: Vec<&str> = text.lines().collect();
        let is_test_attr = |l: &str| l.trim_start().starts_with("#[cfg(") && l.contains("test");
        let cut = lines
            .windows(2)
            .position(|w| is_test_attr(w[0]) && (w[0].contains("mod ") && w[0].contains('{') || w[1].trim_start().starts_with("mod ")))
            .unwrap_or(lines.len());
        lines[..cut].to_vec()
    }

    /// Every `tr("literal")` of the sources must be known to the French table `FR`.
    #[test]
    fn all_literal_labels_have_french() {
        let mut missing = std::collections::BTreeSet::new();
        for (_, text) in sources() {
            // Labels handed to menu / ribbon helpers (`item(ui, "X", ..)`, `self.big(.., "X")`) are
            // translated later with `tr(label)`, so the literal itself must be audited too.
            for line in text.lines() {
                let l = line.trim();
                // Menu table entries (`leaf("caption", "hint", ..)`, `menu("caption", ..)`) and ribbon `cap("id", "english")`.
                let quoted: Vec<&str> = l.split('"').enumerate().filter(|(i, _)| i % 2 == 1).map(|(_, x)| x).collect();
                let from_table: Vec<&str> = if l.starts_with("leaf(\"") || l.starts_with("menu(\"") || l.contains(" leaf(\"") || l.contains(" menu(\"") {
                    quoted.iter().take(2).copied().collect()
                } else if l.contains("cap(\"") {
                    quoted.iter().skip(1).take(1).copied().collect()
                } else {
                    Vec::new()
                };
                for lit in from_table.into_iter().filter(|x| !x.is_empty() && *x != "hint") {
                    if !crate::i18n::is_translated("fr", lit) {
                        missing.insert(lit.to_string());
                    }
                }
                let lit = if let Some(r) = l.strip_prefix("item(ui, \"") {
                    r.split('"').next()
                } else if l.starts_with("self.big(") && l.ends_with("\");") {
                    l[..l.len() - 3].rsplit('"').next()
                } else {
                    None
                };
                if let Some(lit) = lit.filter(|x| !x.is_empty() && !x.contains(',')) {
                    if !crate::i18n::is_translated("fr", lit) && super::lookup(lit).is_none() {
                        missing.insert(lit.to_string());
                    }
                }
            }
            let mut rest = text.as_str();
            while let Some(i) = rest.find("tr(\"") {
                rest = &rest[i + 4..];
                let Some(j) = rest.find('"') else { break };
                let lit = &rest[..j];
                if !lit.is_empty() && !matches!(lit, "%%" | "Totally invented label 42" | "literal" | "Some English label" | "not in the table" | "hint") && !lit.contains('\\') && !crate::i18n::is_translated("fr", lit) && super::lookup(lit).is_none() {
                    missing.insert(lit.to_string());
                }
            }
        }
        assert!(missing.is_empty(), "no French for: {missing:#?}");
    }

    /// A label can reach the interface through a variable (`tr(kind)`), where the audit above cannot
    /// see it: so any text of the program that reads like a message must be in the table.
    #[test]
    fn text_that_reads_like_a_message_has_french() {
        /// Files whose English is by design: the command line, the crash report, the exports, the renderers.
        const ENGLISH_BY_DESIGN: &[&str] = &["cli.rs", "main.rs", "update.rs", "launch.rs", "software.rs", "export.rs", "ui_tests.rs"];
        /// Shown as written, on purpose; an entry that no longer matches anything is removed.
        const AS_IS: &[(&str, &str)] = &[
            ("Dism.exe /Online /Cleanup-Image /AnalyzeComponentStore", "a command to copy and run as administrator"),
            ("Dism.exe /Online /Cleanup-Image /StartComponentCleanup", "a command to copy and run as administrator"),
            ("English (en)", "a language is named in its own words"),
            ("ProgramFiles(x86)", "the name of an environment variable"),
            ("Recycle Bin is only supported on Windows", "the message of a build on another system"),
        ];
        let looks_shown = |l: &str| {
            let t = l.trim();
            let words: Vec<&str> = t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
            words.len() >= 2 && t.starts_with(char::is_uppercase) && words.iter().any(|w| w.chars().any(char::is_lowercase)) && !t.contains("://") && !t.contains("::") && !t.contains('=') && !t.contains('\\')
        };
        let mut missing = std::collections::BTreeSet::new();
        let mut allowed_seen = std::collections::BTreeSet::new();
        for (file, text) in sources() {
            let name = file.rsplit(['\\', '/']).next().unwrap_or(&file);
            let english = ENGLISH_BY_DESIGN.contains(&name);
            for line in production(&text).into_iter().filter(|l| !l.trim_start().starts_with("//")) {
                for lit in quoted(line) {
                    if !looks_shown(&lit) {
                        continue;
                    }
                    if let Some((allowed, _)) = AS_IS.iter().find(|(a, _)| *a == lit) {
                        allowed_seen.insert(allowed.to_string());
                    } else if !english && !FR.iter().any(|(en, _)| shows(&lit, en)) {
                        missing.insert(format!("{lit} ({name})"));
                    }
                }
            }
        }
        assert!(missing.is_empty(), "text shown without French (add it to the table, or to AS_IS with a reason): {missing:#?}");
        let stale: Vec<&str> = AS_IS.iter().map(|(a, _)| *a).filter(|a| !allowed_seen.contains(*a)).collect();
        assert!(stale.is_empty(), "AS_IS entries nothing shows any more: {stale:?}");
    }

    /// Nothing shows these any more. `lookup` drops the accelerators of what it is asked for, so a key
    /// that holds one can never match either.
    #[test]
    fn every_entry_is_still_shown_somewhere() {
        // The UI tests name labels to look for; what they show does not count.
        let literals: Vec<String> = sources().into_iter().filter(|(file, _)| !file.ends_with("ui_tests.rs")).flat_map(|(_, t)| t.lines().filter(|l| !l.trim_start().starts_with("//")).flat_map(quoted).collect::<Vec<String>>()).collect();
        let dead: Vec<&str> = FR.iter().filter(|(en, _)| en.contains('&') || !literals.iter().any(|l| shows(l, en))).map(|(en, _)| *en).collect();
        assert!(dead.is_empty(), "dead entries: {dead:#?}");
    }

    #[test]
    fn french_keeps_the_placeholders_and_the_edges_and_hides_no_bidi_control() {
        fn placeholders(s: &str) -> Vec<&str> {
            let mut v: Vec<&str> = s.split('{').skip(1).filter_map(|r| r.split('}').next()).collect();
            v.sort_unstable();
            v
        }
        let mut bad = Vec::new();
        for (en, fr) in FR.iter().copied() {
            if en.trim().is_empty() || fr.trim().is_empty() {
                bad.push(format!("empty text: {en:?}"));
            }
            // `{}` and `{name}` are filled in by name: a translation must keep every one of them.
            if placeholders(en) != placeholders(fr) {
                bad.push(format!("{en:?} has {:?} but {fr:?} has {:?}", placeholders(en), placeholders(fr)));
            }
            if (en != en.trim()) != (fr != fr.trim()) {
                bad.push(format!("{fr:?} does not start and end with a space as {en:?} does"));
            }
            // Bidirectional overrides reorder what follows them: a spoofed file name, a wrong label.
            if fr.chars().any(|c| matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')) {
                bad.push(format!("{fr:?} holds a bidirectional control"));
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    /// The interface addresses the user as "vous".
    #[test]
    fn french_addresses_the_user_formally() {
        const INFORMAL: &[&str] = &["tu", "toi", "ton", "ta", "tes", "tien", "tienne"];
        let mut hits = Vec::new();
        for (en, fr) in FR {
            let words: Vec<String> = fr.split(|c: char| !c.is_alphabetic() && c != '\'').map(|w| w.to_lowercase()).collect();
            if words.iter().any(|w| INFORMAL.contains(&w.as_str()) || w.starts_with("t'")) {
                hits.push(format!("{en:?} -> {fr:?}"));
            }
        }
        assert!(hits.is_empty(), "the interface says tu: {hits:#?}");
    }
}
