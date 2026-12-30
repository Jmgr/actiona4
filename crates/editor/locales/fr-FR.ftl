editor-menu-file =
    .label = Fichier
    .accesskey = F

editor-menu-file-new =
    .label = Nouveau script
    .accesskey = N

editor-menu-file-open =
    .label = Ouvrir un script…
    .accesskey = O

editor-menu-file-recent =
    .label = Ouvrir un fichier récent

editor-menu-file-clear-recent =
    .label = Effacer la liste des scripts récents

editor-menu-file-save =
    .label = Enregistrer
    .accesskey = E

editor-menu-file-save-as =
    .label = Enregistrer sous…
    .accesskey = R

editor-menu-file-save-copy-as =
    .label = Enregistrer une copie sous…
    .accesskey = C

editor-menu-file-quit =
    .label = Quitter
    .accesskey = Q

editor-menu-edit =
    .label = Édition
    .accesskey = D

editor-menu-edit-undo =
    .label = Annuler
    .history-label = { editor-menu-edit-undo.label } { $edit }
    .accesskey = A

editor-menu-edit-redo =
    .label = Rétablir
    .history-label = { editor-menu-edit-redo.label } { $edit }
    .accesskey = R

editor-history-insert = l’insertion d’une action
editor-history-move =
    { $count ->
        [one] le déplacement d’une action
       *[other] le déplacement de { $count } actions
    }
editor-history-copy =
    { $count ->
        [one] la copie d’une action
       *[other] la copie de { $count } actions
    }
editor-history-cut =
    { $count ->
        [one] la coupe d’une action
       *[other] la coupe de { $count } actions
    }
editor-history-paste =
    { $count ->
        [one] le collage d’une action
       *[other] le collage de { $count } actions
    }
editor-history-duplicate =
    { $count ->
        [one] la duplication d’une action
       *[other] la duplication de { $count } actions
    }
editor-history-delete =
    { $count ->
        [one] la suppression d’une action
       *[other] la suppression de { $count } actions
    }
editor-history-invert-enabled = l’inversion des états d’activation
editor-history-enable = l’activation de lignes
editor-history-disable = la désactivation de lignes
editor-history-edit-label = la modification d’une étiquette
editor-history-edit-comment = la modification d’un commentaire

editor-menu-edit-cut =
    .label = Couper
    .accesskey = U

editor-menu-edit-copy =
    .label = Copier
    .accesskey = P

editor-menu-edit-paste =
    .label = Coller
    .accesskey = O

editor-menu-edit-duplicate =
    .label = Dupliquer
    .accesskey = Q

editor-menu-edit-selection =
    .label = Sélection

editor-menu-edit-enabled-state =
    .label = Activer/Désactiver

editor-menu-edit-enable-selection =
    .label = Activer la sélection

editor-menu-edit-disable-selection =
    .label = Désactiver la sélection

editor-menu-edit-invert-enabled =
    .label = Inverser l’état des éléments sélectionnés

editor-menu-edit-enable-all =
    .label = Tout activer

editor-menu-edit-disable-all =
    .label = Tout désactiver

editor-menu-edit-toggle-enabled =
    .label = Activer ou désactiver
    .accesskey = A

editor-menu-edit-filter =
    .label = Filtrer les actions
    .accesskey = F

editor-menu-edit-select-all =
    .label = Tout sélectionner
    .accesskey = T

editor-menu-edit-select-none =
    .label = Tout désélectionner
    .accesskey = D

editor-menu-edit-invert-selection =
    .label = Inverser la sélection
    .accesskey = I

editor-menu-edit-delete-action =
    .label = Supprimer l’action
    .accesskey = S

editor-menu-edit-move-up =
    .label = Monter l’action
    .accesskey = M

editor-menu-edit-move-down =
    .label = Descendre l’action
    .accesskey = E

editor-menu-tools =
    .label = Outils
    .accesskey = O

editor-menu-tools-command-palette =
    .label = Palette de commandes…
    .accesskey = C

editor-menu-tools-settings =
    .label = Paramètres…
    .accesskey = P
editor-menu-tools-keyboard-shortcuts =
    .label = Raccourcis clavier…
    .accesskey = R

editor-command-palette-placeholder = Rechercher une commande…
editor-command-palette-empty = Aucune commande correspondante

editor-menu-script =
    .label = Script
    .accesskey = S

editor-menu-script-run =
    .label = Exécuter
    .accesskey = E

editor-menu-script-stop =
    .label = Arrêter
    .accesskey = A

editor-interactive-unavailable = Outils interactifs indisponibles
editor-execution-starting = Démarrage…
editor-execution-running = Exécution en cours
editor-execution-stopping = Arrêt…
editor-execution-completed = Exécution terminée
editor-execution-stopped = Exécution arrêtée
editor-execution-forced = Processus arrêté après expiration du délai
editor-execution-failed = Échec du script
editor-execution-worker-failed = Échec du processus d’exécution

editor-menu-window =
    .label = Fenêtre
    .accesskey = T

editor-menu-window-toolbar =
    .label = Barre d’outils
    .accesskey = B

editor-menu-window-actions =
    .label = Actions
    .accesskey = A

editor-menu-window-parameters =
    .label = Paramètres
    .accesskey = P

editor-panel-detach = Détacher
editor-panel-dock = Ancrer
editor-panel-close = Fermer

editor-menu-help =
    .label = ?
    .accesskey = ?
editor-menu-help-help =
    .label = Aide
    .accesskey = A
editor-menu-help-about =
    .label = À propos…
    .accesskey = p

editor-about-title = À propos d’Actiona
editor-about-tagline = Automatisation de tâches depuis 2005
editor-about-license = Licence { $license }

editor-panel-actions = Actions
editor-action-filter-placeholder = Filtrer les actions…
editor-panel-script = Script
editor-script-filter-placeholder = Filtrer les actions du script…
editor-script-filter-scope = Filtrer par
editor-script-filter-everything = Tout
editor-script-filter-name = Nom de l’action
editor-script-no-matches = Aucune action correspondante
editor-script-empty = Glissez une action ici pour commencer votre script
editor-untitled = Sans titre
editor-opening = Ouverture du script…
editor-open-failed = Impossible d’ouvrir le script
editor-new-question = Enregistrer les modifications avant de créer un nouveau script ?
editor-copy-suffix = Copie
editor-save-copy-same-path = Choisissez un autre fichier. Ce chemin désigne le script actuel.
editor-open-question = Enregistrer les modifications avant d’ouvrir un autre script ?
editor-open-invalid = Sélectionnez un seul fichier .actiona.
editor-save-preparing = Préparation du script…
editor-save-copying = Copie du script…
editor-save-writing = Enregistrement du script…
editor-save-failed = Impossible d’enregistrer le script
editor-save-conflict = Le fichier a été modifié sur le disque. Utilisez « Enregistrer sous » pour enregistrer vos modifications dans un autre fichier.
editor-close-question = Enregistrer les modifications avant de quitter ?
editor-close-save = Enregistrer
editor-close-discard = Ne pas enregistrer

editor-settings-title = Paramètres
editor-settings-search = Rechercher un paramètre…
editor-settings-empty = Aucun paramètre correspondant
editor-settings-general = Général
editor-settings-updates = Mises à jour
editor-settings-recent-files = Nombre maximal de fichiers récents
editor-settings-recent-files-help = Indiquez 0 pour désactiver l’historique des fichiers récents.
editor-settings-undo-history-limit = Taille maximale de l’historique d’annulation
editor-settings-undo-history-limit-help = Nombre maximal de modifications du script conservées pour l’annulation et le rétablissement. Indiquez 0 pour désactiver cet historique.
editor-settings-update-check = Rechercher automatiquement les mises à jour
editor-settings-update-check-help = Vérifie si une nouvelle version d’Actiona est disponible.
editor-settings-update-check-now = Rechercher les mises à jour
editor-settings-update-checking = Recherche en cours…
editor-settings-update-current = Actiona est à jour.
editor-settings-update-available = Mise à jour disponible
editor-settings-update-failed = Impossible de rechercher les mises à jour. Réessayez.
editor-settings-language = Langue
editor-settings-language-system = Système
editor-settings-theme = Thème
editor-settings-theme-system = Système
editor-settings-theme-light = Clair
editor-settings-theme-dark = Sombre
editor-settings-save-failed = Impossible d’enregistrer la modification. Vérifiez le fichier de configuration et réessayez.
editor-shortcuts-title = Raccourcis clavier
editor-shortcuts-scope-editor = Éditeur
editor-shortcuts-scope-script = Panneau de script
editor-shortcuts-search = Rechercher une commande ou un raccourci
editor-shortcuts-empty = Aucun raccourci correspondant
editor-shortcuts-command-column = Commande
editor-shortcuts-binding-column = Raccourci
editor-shortcuts-scope-column = Portée
editor-shortcuts-change = Modifier le raccourci
editor-shortcuts-recording = Appuyez sur une combinaison de touches
editor-shortcuts-clear = Effacer
editor-shortcuts-reset = Rétablir par défaut
editor-shortcuts-unassigned = Non attribué
editor-shortcuts-save = Valider
editor-shortcuts-reassign = Réattribuer
editor-shortcuts-conflict = Déjà attribué à { $command }.
editor-shortcuts-invalid-key = Choisissez une autre combinaison de touches.
editor-shortcuts-invalid-settings = Les raccourcis enregistrés contiennent des combinaisons invalides ou en conflit. Les raccourcis par défaut sont actifs.

editor-script-label = Libellé
editor-script-type = Type d’action
editor-script-parameters = Résumé
editor-script-comment = Commentaire
editor-script-cut = { editor-menu-edit-cut.label }
editor-script-copy = { editor-menu-edit-copy.label }
editor-script-duplicate = { editor-menu-edit-duplicate.label }
editor-script-cut-contents = Couper le contenu
editor-script-copy-contents = Copier le contenu
editor-script-paste-before = Coller avant
editor-script-paste-branch = Coller dans la branche
editor-script-paste-end = Coller à la fin
editor-script-enable = Activer
editor-script-disable = Désactiver
editor-script-delete = Supprimer
editor-script-expand = Développer
editor-script-collapse = Réduire
editor-script-edit-label = Modifier le libellé
editor-script-edit-comment = Modifier le commentaire
editor-script-comment-edit-keys = Entrée pour appliquer · Maj+Entrée pour un saut de ligne
editor-script-duplicate-label = Ce libellé est déjà utilisé.
editor-script-edit-failed = Cette ligne n’est plus disponible.
editor-script-reset-column-layout = Réinitialiser la disposition des colonnes
editor-script-fit-column = Ajuster la colonne au contenu
editor-script-drag-more = … et { $count } de plus

editor-branch =
    .body = Corps
    .ok = OK
    .yes = Oui
    .no = Non
    .cancel = Annuler
    .true = Vrai
    .false = Faux
    .timeout = Délai dépassé
    .pressed = Enfoncé
    .released = Relâché
    .default = Par défaut

editor-panel-parameters = Paramètres
editor-param-empty = Sélectionnez une ou plusieurs actions du même type.
editor-param-branches = Les branches n’ont pas de paramètres.
editor-param-none = Aucun paramètre
editor-param-pick-file = Choisir un fichier…
editor-param-pick-folder = Choisir un dossier…
editor-param-text-hint = Saisir du texte
editor-param-modified = { $count ->
        [one] { $count } modifié
       *[other] { $count } modifiés
    }
editor-param-mixed = Plusieurs valeurs
editor-param-variable-hint = Ex. my_variable
    .help = Saisissez `my_variable` pour accéder au résultat avec `vars.my_variable` dans les scripts.
editor-param-expression-hint = Expression JS/TS
editor-param-label-hint = Choisir ou saisir une étiquette
editor-param-duration-hint = Ex. 500 ms
    .help = Saisissez une durée telle que 500 ms ou 1 min 30 s. Un nombre seul indique des millisecondes.
editor-param-durations = Choisir une durée
# Les unités sont aussi acceptées lors de la saisie. Dans .aliases, séparez
# les autres formes par des virgules. Utilisez un seul mot par forme.
editor-duration-ns = ns
    .aliases = nanoseconde, nanosecondes
editor-duration-us = µs
    .aliases = microseconde, microsecondes
editor-duration-ms = ms
    .aliases = milliseconde, millisecondes
editor-duration-s = s
    .aliases = seconde, secondes
editor-duration-min = min
    .aliases = minute, minutes
editor-duration-hour = heure
    .aliases = heures
editor-param-clear = Effacer la valeur
editor-param-value = Valeur
editor-param-script = Expression de script
editor-param-expr = Expr
editor-param-coordinates = Coordonnées
editor-param-expand = Ouvrir l’éditeur multiligne
editor-param-apply = Appliquer
editor-param-labels = Choisir une étiquette
editor-param-required = Choisissez une valeur.
editor-param-integer = Saisissez un nombre entier.
editor-param-unsigned-integer = Saisissez un entier positif ou nul.
editor-param-decimal = Saisissez un nombre fini.
editor-param-min = La valeur doit être supérieure ou égale à { $limit }.
editor-param-max = La valeur doit être inférieure ou égale à { $limit }.
editor-param-length = Saisissez au maximum { $limit } caractères.
editor-param-schema-invalid = Schéma JSON invalide. { $detail }
editor-param-schema-object = La sortie structurée native nécessite un schéma JSON de type objet.
editor-param-position = Saisissez un nombre entier pour X et pour Y.
editor-param-pick-position = Maintenez le bouton enfoncé et déplacez le pointeur. Relâchez pour choisir la position ou appuyez sur Échap pour annuler.
editor-param-insert-position = Maintenez le bouton enfoncé et déplacez le pointeur. Relâchez pour insérer new Point(x, y) ou appuyez sur Échap pour annuler.
editor-param-pick-position-wayland = La sélection d’une position à l’écran est indisponible sous Wayland. Saisissez X et Y manuellement.
editor-param-duration = Saisissez une durée, par exemple 500ms ou 2s.
editor-param-no-undo = L’annulation est désactivée. Supprimer une branche efface définitivement ses actions.
editor-history-edit-parameter = la modification d’un paramètre
editor-platform-supported = Compatible avec { $platform }
editor-platform-unsupported = Incompatible avec { $platform }

editor-array-edit = Modifier les éléments du tableau
editor-branches-edit = Modifier les branches
editor-cases-edit = Modifier les cas
editor-cases-add = Ajouter un cas
editor-cases-empty = Aucun cas
editor-cases-expression = Expression du cas
editor-cases-required = Saisissez une expression pour ce cas.
editor-cases-hint = Le premier cas correspondant est exécuté. Si aucun cas ne correspond, la branche par défaut est exécutée.
editor-cases-example = Ex. "prêt", 42 ou vars.statut
editor-input-name = { $index }. { $name }
editor-input-edit = Modifier les conditions d’attente
editor-input-add = Ajouter une condition
editor-input-group = Ajouter un groupe
editor-input-required = Ajoutez au moins une condition à ce groupe.
editor-input-invalid = Retirez cette action. Elle ne peut pas servir d’attente.
editor-input-all = Attendre que toutes les conditions soient remplies.
editor-input-any = Continuer dès qu’une condition est remplie.
editor-input-timeout = Délai maximal de { $value }

editor-list-empty = Aucun élément
editor-list-add = Ajouter un élément
editor-list-up = Monter
editor-list-down = Descendre
editor-list-remove = Supprimer
editor-list-mixed = Plusieurs valeurs. Appliquer cette liste remplacera celles de toutes les actions sélectionnées.
editor-branches-add = Ajouter une branche
editor-branch-name = Nom de la branche
editor-branches-empty = Saisissez un nom de branche.
editor-branches-duplicate = Chaque branche doit avoir un nom unique.
editor-array-text = Texte
editor-array-number = Nombre
editor-array-boolean = Booléen
editor-array-null = Null
editor-array-expression = Expression
editor-array-expression-required = Saisissez une expression pour cet élément.
editor-array-first = Première valeur
editor-array-second = Deuxième valeur

editor-ai-disabled = L’IA est désactivée
editor-ai-refresh = Actualiser le catalogue public depuis models.dev. Aucune clé API ne sera envoyée.
editor-ai-image-refresh = Actualiser models.dev. Si aucun modèle d’image OpenAI n’est suggéré, interroger aussi OpenAI avec la clé enregistrée.
editor-ai-image-failed = Impossible d’actualiser les modèles d’image. Vérifiez la connexion enregistrée et réessayez.
editor-ai-server-refresh = Lister les modèles avec la connexion et les identifiants enregistrés. Enregistrez d’abord les modifications.
editor-ai-server-failed = Impossible de lister les modèles. Vérifiez la connexion enregistrée et réessayez.
editor-ai-installed-models = Modèles installés
editor-ai-available-models = Modèles disponibles
editor-ai-local-refresh = Actualiser les modèles locaux
editor-ai-local-failed = Impossible de lister les modèles locaux. Vérifiez que le serveur est démarré et réessayez, ou saisissez un identifiant de modèle.
editor-ai-server-models = Modèles sur ce serveur
editor-ai-server-unverified = Prise en charge du texte non vérifiée
editor-ai-cancel = Annuler le chargement des modèles
editor-ai-failed = Impossible d’actualiser models.dev. Le catalogue hors ligne reste disponible. Cliquez pour réessayer.
editor-ai-selection = Catalogue public · L’accès dépend de votre compte
editor-ai-default = Modèle de la connexion
editor-ai-manual = Saisir un identifiant de modèle…
editor-ai-empty = Aucun modèle de texte suggéré pour cette connexion
editor-ai-snapshots = Versions datées
editor-ai-browse = Revenir à la liste des modèles
editor-ai-search = Rechercher un modèle par nom ou identifiant
editor-ai-rates = Tarif de base en USD par million de jetons (entrée / sortie)
editor-ai-context-short = contexte
editor-ai-context = jetons de contexte
editor-ai-output = jetons en sortie au maximum
editor-settings-ai = IA
editor-settings-disable-ai = Désactiver l’IA
editor-settings-disable-ai-help = Dans l’éditeur et l’exécuteur, les actions d’IA échouent lorsqu’un script les exécute. Les connexions et les clés API enregistrées sont conservées.
editor-ai-manage = Gérer les connexions…
editor-ai-connections = Connexions à l’IA
editor-ai-connections-help = Gérez les comptes, les clés API et les modèles de l’éditeur et de l’exécuteur sur cet ordinateur.
editor-ai-first = Ajoutez votre premier fournisseur d’IA
editor-ai-add = Ajouter une connexion…
editor-ai-choose-provider = Choisir un fournisseur
editor-ai-generation = Générer du texte et des nombres
editor-ai-discovery = Découverte uniquement. Ces connexions ne permettent pas encore d’exécuter les actions de génération.
editor-ai-name = Nom de la connexion
editor-ai-endpoint = URL du serveur
editor-ai-reset = Réinitialiser
editor-ai-endpoint-warning = Changer de serveur efface les choix par défaut. Remplacez ou supprimez la clé précédente avant d’enregistrer.
editor-ai-key = Clé API
editor-ai-configured = Configurée
editor-ai-add-key = Ajouter une clé…
editor-ai-replace-key = Remplacer la clé…
editor-ai-remove-key = Supprimer la clé
editor-ai-removing = La clé sera supprimée à l’enregistrement
editor-ai-undo-key = Annuler
editor-ai-text-model = Modèle de texte par défaut
editor-ai-no-model = Aucun modèle par défaut
editor-ai-default-account = ★ Compte par défaut
editor-ai-make-default = Définir comme compte par défaut
editor-ai-defaults = Choix automatiques
editor-ai-size-suggestions = Tailles suggérées
editor-ai-quality-suggestions = Qualités suggérées
editor-ai-image-model = Modèle d’image par défaut
editor-ai-empty-images = Aucun modèle d’image suggéré. Actualisez une connexion enregistrée ou saisissez un identifiant.
editor-ai-text-defaults = Génération de texte, de nombres et de JSON
editor-ai-image-defaults = Génération d’images
editor-ai-defaults-help = Ces choix s’appliquent immédiatement quand un script ne précise pas de fournisseur.
editor-ai-automatic = Automatique
editor-ai-unsupported-default = Le choix actuel ne permet pas d’exécuter les actions de génération.
editor-ai-no-match = Aucune connexion correspondante.
editor-ai-ambiguous = Plusieurs fournisseurs correspondent. Choisissez une connexion ci-dessous.
editor-ai-test = Tester la connexion
editor-ai-stop-test = Annuler le test
editor-ai-test-ok = Catalogue de modèles accessible. Aucune demande de génération n’a été envoyée.
editor-ai-delete = Supprimer
editor-ai-delete-help = Supprimer cette connexion, sa clé enregistrée et ses choix par défaut ? Les scripts qui utilisent ce nom auront besoin d’une autre connexion.
editor-ai-replacement = Choisissez le nouveau compte par défaut.
editor-ai-save = Enregistrer
editor-ai-working = Opération en cours…
editor-ai-saved = Modifications enregistrées.
editor-ai-discard-question = Abandonner les modifications non enregistrées de cette connexion ?
editor-ai-discard = Abandonner
editor-ai-keep = Continuer la modification
editor-ai-empty-name = Saisissez un nom de connexion.
editor-ai-duplicate = Ce fournisseur a déjà un compte portant ce nom.
editor-ai-key-required = Saisissez une clé API valide sur une seule ligne.
editor-ai-invalid-url = Saisissez une URL HTTP ou HTTPS sans identifiants, paramètres ni fragment.
editor-ai-insecure = Une clé API exige HTTPS sauf si le serveur est sur cet ordinateur.
editor-ai-change-key = Remplacez ou supprimez la clé en changeant de serveur.
editor-ai-invalid-model = Vérifiez l’identifiant du modèle.
editor-ai-unsupported = Le stockage des clés API est actuellement disponible uniquement sous Linux.
editor-ai-locked = Déverrouillez le trousseau de clés du système et réessayez.
editor-ai-cancelled = Authentification annulée.
editor-ai-keyring = Le trousseau système est indisponible. Vérifiez votre session Secret Service.
editor-ai-rollback = Les modifications n’ont pas été enregistrées. Une nouvelle clé peut subsister dans le trousseau.
editor-ai-cleanup = Modifications enregistrées. L’ancienne clé n’a pas pu être retirée du trousseau.
editor-ai-changed = La connexion ou les choix par défaut ont changé. Rouvrez le gestionnaire de connexions pour voir les modifications.
editor-ai-auth = Le serveur a refusé la clé API (401).
editor-ai-forbidden = L’accès au catalogue a été refusé (403).
editor-ai-rate = Limite de requêtes atteinte. Réessayez plus tard (429).
editor-ai-timeout = Le serveur a mis trop de temps à répondre.
editor-ai-redirect = Le serveur a redirigé la requête. Vérifiez l’URL.
editor-ai-response = Le serveur a renvoyé un catalogue invalide ou trop volumineux.
editor-ai-network = Catalogue inaccessible. Vérifiez l’URL du serveur et le réseau.
editor-ai-save-failed = Impossible d’enregistrer les connexions. Vérifiez les permissions du fichier.
editor-ai-load-failed = Impossible de charger les connexions. Vérifiez les paramètres et rouvrez le gestionnaire de connexions.
