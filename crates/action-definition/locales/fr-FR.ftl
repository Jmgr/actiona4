action-category =
    .ai = IA
    .mouse = Souris
    .keyboard = Clavier
    .window = Fenêtre
    .file-system = Système de fichiers
    .data = Données
    .flow = Contrôle du flux
    .random = Aléatoire
    .system = Système
    .clipboard = Presse-papiers
    .ui = Interface utilisateur

action-click =
    .name = Clic
    .description = Cliquer à une position à l’écran.

action-click-position =
    .name = Position
    .description = Laissez vide pour cliquer à la position actuelle du pointeur.
    .placeholder = Position actuelle

action-click-button =
    .name = Bouton
    .description = Le bouton de la souris à utiliser pour le clic.

action-click-relative-position =
    .name = Position relative
    .description = Indique si la position est relative à la position actuelle du pointeur.

action-click-amount =
    .name = Nombre de clics
    .description = Le nombre de clics à effectuer.

action-click-interval =
    .name = Intervalle
    .description = Le délai entre deux clics consécutifs.

action-click-duration =
    .name = Durée
    .description = La durée pendant laquelle le bouton reste enfoncé à chaque clic.

enum-mouse-button =
    .left = Gauche
    .middle = Central
    .right = Droit
    .back = Précédent
    .forward = Suivant

action-button-condition =
    .name = État d’un bouton de la souris
    .description = Poursuivre l’exécution selon qu’un bouton de la souris est enfoncé ou relâché.

action-double-click =
    .name = Double-clic
    .description = Double-cliquer à une position à l’écran.

action-double-click-delay =
    .name = Délai
    .description = Le délai entre les deux clics.

action-get-cursor-position =
    .name = Lire la position du pointeur
    .description = Enregistrer la position actuelle du pointeur de la souris.

action-get-cursor-position-result =
    .name = Résultat
    .description = La variable qui reçoit la position du pointeur.

action-message-box =
    .name = Boîte de message
    .description = Afficher un message et poursuivre l’exécution selon le bouton choisi.

action-message-box-title =
    .name = Titre
    .description = Le titre affiché dans la boîte de message.
    .placeholder = Sans titre

action-message-box-text =
    .name = Texte
    .description = Saisissez du texte dans le format choisi ou utilisez une expression de script qui renvoie du texte ou une image.

action-message-box-format =
    .name = Format
    .description = Le mode automatique détecte le HTML. Choisissez Texte brut pour afficher les balises telles quelles. Insérez une variable image avec <img src="vars.image"> en HTML ou ![Aperçu](vars.image) en Markdown.

enum-message-box-format =
    .automatic = Automatique
    .plain-text = Texte brut
    .html = HTML
    .markdown = Markdown

action-message-box-buttons =
    .name = Boutons
    .description = Les boutons affichés dans la boîte de message.

enum-message-box-buttons =
    .ok = OK
    .ok-cancel = OK / Annuler
    .yes-no = Oui / Non
    .yes-no-cancel = Oui / Non / Annuler

action-message-box-icon =
    .name = Icône
    .description = L’icône affichée dans la boîte de message.

enum-message-box-icon =
    .info = Information
    .warning = Avertissement
    .error = Erreur

action-message-box-button-labels = Libellés des boutons

action-message-box-ok-label =
    .name = Libellé de OK
    .description = Le libellé personnalisé du bouton OK.
    .placeholder = Par défaut

action-message-box-yes-label =
    .name = Libellé de Oui
    .description = Le libellé personnalisé du bouton Oui.
    .placeholder = { action-message-box-ok-label.placeholder }

action-message-box-no-label =
    .name = Libellé de Non
    .description = Le libellé personnalisé du bouton Non.
    .placeholder = { action-message-box-ok-label.placeholder }

action-message-box-cancel-label =
    .name = Libellé d’Annuler
    .description = Le libellé personnalisé du bouton Annuler.
    .placeholder = { action-message-box-ok-label.placeholder }

action-move-cursor =
    .name = Déplacer le pointeur
    .description = Déplacer le pointeur de la souris vers une position à l’écran.

action-move-cursor-position =
    .name = Position
    .description = La position à l’écran vers laquelle déplacer le pointeur.

action-move-cursor-speed =
    .name = Vitesse
    .description = La vitesse de déplacement du pointeur en pixels par seconde.

action-move-cursor-tween =
    .name = Interpolation
    .description = La fonction d’accélération du pointeur.

enum-tween =
    .back-in = Dépassement au départ
    .back-in-out = Dépassement au départ et à l’arrivée
    .back-out = Dépassement à l’arrivée
    .bounce-in = Rebond au départ
    .bounce-in-out = Rebond au départ et à l’arrivée
    .bounce-out = Rebond à l’arrivée
    .circ-in = Circulaire au départ
    .circ-in-out = Circulaire au départ et à l’arrivée
    .circ-out = Circulaire à l’arrivée
    .cubic-in = Cubique au départ
    .cubic-in-out = Cubique au départ et à l’arrivée
    .cubic-out = Cubique à l’arrivée
    .elastic-in = Élastique au départ
    .elastic-in-out = Élastique au départ et à l’arrivée
    .elastic-out = Élastique à l’arrivée
    .expo-in = Exponentielle au départ
    .expo-in-out = Exponentielle au départ et à l’arrivée
    .expo-out = Exponentielle à l’arrivée
    .linear = Linéaire
    .quad-in = Quadratique au départ
    .quad-in-out = Quadratique au départ et à l’arrivée
    .quad-out = Quadratique à l’arrivée
    .quart-in = Quartique au départ
    .quart-in-out = Quartique au départ et à l’arrivée
    .quart-out = Quartique à l’arrivée
    .quint-in = Quintique au départ
    .quint-in-out = Quintique au départ et à l’arrivée
    .quint-out = Quintique à l’arrivée
    .sine-in = Sinusoïdale au départ
    .sine-in-out = Sinusoïdale au départ et à l’arrivée
    .sine-out = Sinusoïdale à l’arrivée

action-move-cursor-perlin-scale =
    .name = Échelle de Perlin
    .description = L’échelle du bruit de Perlin appliqué au déplacement du pointeur.

action-move-cursor-perlin-amplitude =
    .name = Amplitude de Perlin
    .description = L’amplitude du bruit de Perlin appliqué au déplacement du pointeur.

action-move-cursor-target-randomness =
    .name = Écart maximal
    .description = La distance maximale en pixels entre le point visé et la position finale aléatoire.

action-move-cursor-interval =
    .name = Intervalle
    .description = Le délai entre deux mises à jour de la position du pointeur.

action-set-cursor-position =
    .name = Définir la position du pointeur
    .description = Placer immédiatement le pointeur de la souris à la position indiquée.

action-set-cursor-position-position =
    .name = Position
    .description = La position à l’écran où placer le pointeur.

action-press =
    .name = Enfoncer un bouton de la souris
    .description = Enfoncer un bouton de la souris et le maintenir enfoncé.

action-press-position =
    .name = Position
    .description = Laissez vide pour enfoncer le bouton à la position actuelle du pointeur.
    .placeholder = { action-click-position.placeholder }

action-press-button =
    .name = Bouton
    .description = Le bouton de la souris à enfoncer.

action-release =
    .name = Relâcher un bouton de la souris
    .description = Relâcher un bouton de la souris.

action-release-button =
    .name = Bouton
    .description = Le bouton de la souris à relâcher. Par défaut, le dernier bouton enfoncé est relâché.
    .placeholder = { summary-last-button }

action-scroll =
    .name = Faire défiler
    .description = Actionner la molette de la souris.

action-scroll-amount =
    .name = Quantité
    .description = Nombre de crans de molette. Une valeur positive fait défiler vers le bas ou la droite, une valeur négative vers le haut ou la gauche. Par exemple, sur l’axe vertical, −3 fait défiler de trois crans vers le haut. La distance dépend des paramètres du système et de l’application.

action-scroll-axis =
    .name = Axe
    .description = L’axe de défilement.

enum-axis =
    .horizontal = Horizontal
    .vertical = Vertical

action-wait-for-button =
    .name = Attendre un bouton de la souris
    .description = Attendre qu’un bouton de la souris soit enfoncé ou relâché.

action-wait-for-button-button =
    .name = Bouton
    .description = Le bouton de la souris à surveiller. Par défaut, tous les boutons sont surveillés.
    .placeholder = Tous les boutons

action-wait-for-button-direction =
    .name = Évènement
    .description = L’évènement à attendre. Par défaut, l’enfoncement et le relâchement sont pris en compte.
    .placeholder = Tout évènement

enum-button-direction =
    .press = Enfoncement
    .release = Relâchement

action-wait-for-movement =
    .name = Attendre un mouvement du pointeur
    .description = Attendre que le pointeur de la souris se déplace.

action-wait-for-scroll =
    .name = Attendre un défilement
    .description = Attendre que la molette de la souris soit actionnée.

action-wait-for-scroll-axis =
    .name = Axe
    .description = L’axe de défilement à surveiller. Par défaut, tous les axes sont surveillés.
    .placeholder = Tous les axes

enum-clipboard-mode =
    .clipboard = Standard
    .selection = Sélection

-clipboard-modes = Utilisez Ctrl+V pour coller le contenu du presse-papiers standard. Sous Linux, un clic du milieu colle le dernier texte sélectionné.

action-clear-clipboard =
    .name = Vider le presse-papiers
    .description = Effacer le contenu du presse-papiers.

action-clear-clipboard-mode =
    .name = Presse-papiers
    .description = Choisissez le presse-papiers à vider. { -clipboard-modes }

action-get-clipboard-text =
    .name = Lire le texte du presse-papiers
    .description = Enregistrer le texte actuel du presse-papiers.

action-get-clipboard-text-result =
    .name = Résultat
    .description = La variable qui reçoit le texte du presse-papiers.

action-get-clipboard-text-mode =
    .name = Presse-papiers
    .description = Choisissez le presse-papiers à lire. { -clipboard-modes }

action-set-clipboard-text =
    .name = Définir le texte du presse-papiers
    .description = Écrire du texte dans le presse-papiers.

action-set-clipboard-text-text =
    .name = Texte
    .description = Le texte à écrire dans le presse-papiers.

action-set-clipboard-text-mode =
    .name = Presse-papiers
    .description = Choisissez le presse-papiers dans lequel écrire le texte. { -clipboard-modes }

action-wait-for-clipboard-changed =
    .name = Attendre une modification du presse-papiers
    .description = Attendre que le contenu du presse-papiers change.

action-wait-for-clipboard-changed-check-interval =
    .name = Intervalle de vérification
    .description = Le délai entre deux vérifications du presse-papiers.

action-wait-for-clipboard-changed-mode =
    .name = Presse-papiers
    .description = Choisissez le presse-papiers à surveiller. { -clipboard-modes }

action-code =
    .name = Code
    .description = Exécuter du code source et poursuivre par l’une des branches nommées qu’il définit.

action-code-source =
    .name = Source
    .description = Le code source à exécuter.

action-code-branches =
    .name = Branches
    .description = Les branches nommées que le code source peut emprunter.

action-open =
    .name = Ouvrir
    .description = Ouvrir un fichier, un dossier ou une URL et continuer sans attendre la fermeture de l’application.

action-open-path =
    .name = Chemin ou URL
    .description = Choisir un fichier ou un dossier, ou saisir une URL comme https://example.com ou mailto:bonjour@example.com.

action-open-with-app =
    .name = Ouvrir avec
    .description = Le nom du programme ou le chemin de son exécutable. Laisser vide pour utiliser l’application par défaut.
    .placeholder = Application par défaut

action-test =
    .name = Test
    .description = Action expérimentale pour tester le comportement de l’éditeur.

action-test-percent =
    .name = Pourcentage
    .description = Le pourcentage utilisé par l’action de test.

action-test-simulation = Simulation

action-test-duration =
    .name = Durée
    .description = La durée utilisée par l’action de test.

action-goto =
    .name = Aller à un repère
    .description = Reprendre l’exécution à l’action portant le repère indiqué.

action-goto-target =
    .name = Cible
    .description = Le repère auquel reprendre l’exécution.

action-stop =
    .name = Arrêter
    .description = Arrêter l’exécution.

action-exit =
    .name = Quitter
    .description = Arrêter l’exécution et quitter l’application.

action-marker =
    .name = Repère
    .description = Marquer un emplacement dans la liste des actions auquel d’autres actions peuvent accéder.

action-wait =
    .name = Attendre
    .description = Attendre pendant une durée donnée.

action-wait-duration =
    .name = Durée
    .description = La durée de l’attente.

action-wait-until =
    .name = Attendre jusqu’à ce que
    .description = Attendre qu’une condition devienne vraie.

action-wait-until-condition =
    .name = Condition
    .description = Saisissez une expression JavaScript ou TypeScript qui renvoie true ou false. L’attente prend fin quand elle renvoie true.

action-wait-until-poll-interval =
    .name = Intervalle de vérification
    .description = Le délai entre deux vérifications de la condition.

action-wait-while =
    .name = Attendre tant que
    .description = Attendre tant qu’une condition reste vraie.

action-wait-while-condition =
    .name = Condition
    .description = Saisissez une expression JavaScript ou TypeScript qui renvoie true ou false. L’attente prend fin quand elle renvoie false.

action-wait-while-poll-interval =
    .name = Intervalle de vérification
    .description = Le délai entre deux vérifications de la condition.

action-random-branch =
    .name = Branche aléatoire
    .description = Choisir une branche au hasard.

action-random-branch-branches =
    .name = Branches
    .description = Les branches parmi lesquelles choisir.

action-random-item =
    .name = Élément aléatoire
    .description = Enregistrer un élément choisi au hasard dans un tableau.

action-random-item-array =
    .name = Tableau
    .description = Le tableau dans lequel choisir un élément.

action-random-item-result =
    .name = Résultat
    .description = La variable qui reçoit l’élément choisi.

action-random-integer =
    .name = Entier aléatoire
    .description = Enregistrer un entier choisi au hasard entre deux bornes incluses.

action-random-integer-minimum =
    .name = Minimum
    .description = La borne inférieure incluse.

action-random-integer-maximum =
    .name = Maximum
    .description = La borne supérieure incluse.

action-random-integer-result =
    .name = Résultat
    .description = La variable qui reçoit l’entier choisi.

action-random-number =
    .name = Nombre aléatoire
    .description = Enregistrer un nombre choisi au hasard dans un intervalle.

action-random-number-minimum =
    .name = Minimum
    .description = La borne inférieure incluse.

action-random-number-maximum =
    .name = Maximum
    .description = La borne supérieure exclue.

action-random-number-result =
    .name = Résultat
    .description = La variable qui reçoit le nombre choisi.

action-random-string =
    .name = Chaîne aléatoire
    .description = Enregistrer une chaîne composée de caractères choisis au hasard.

action-random-string-length =
    .name = Longueur
    .description = Le nombre de caractères du résultat.

action-random-string-characters =
    .name = Caractères
    .description = Les caractères parmi lesquels choisir.

action-random-string-result =
    .name = Résultat
    .description = La variable qui reçoit la chaîne générée.

action-for =
    .name = Boucle Pour
    .description = Exécuter le corps de la boucle une fois pour chaque indice inférieur à la limite.

action-for-count =
    .name = Nombre d’itérations
    .description = Le nombre de fois que le corps de la boucle doit être exécuté.

action-for-index-variable =
    .name = Variable d’indice
    .description = La variable qui reçoit l’indice courant, en commençant à zéro.

action-for-each =
    .name = Boucle Pour chaque
    .description = Exécuter le corps de la boucle une fois pour chaque élément d’un tableau.

action-for-each-array =
    .name = Tableau
    .description = Le tableau à parcourir.

action-for-each-item-variable =
    .name = Variable d’élément
    .description = La variable qui reçoit l’élément courant du tableau.

action-loop =
    .name = Boucle
    .description = Répéter le corps de la boucle jusqu’à son interruption, à l’arrêt de l’exécution ou à la fermeture de l’application.

action-while =
    .name = Boucle Tant que
    .description = Répéter le corps de la boucle tant qu’une condition est vraie.

action-while-condition =
    .name = Condition
    .description = Une expression JavaScript ou TypeScript qui doit renvoyer true ou false à chaque itération.

action-break =
    .name = Sortir de la boucle
    .description = Quitter la boucle englobante la plus proche.

action-continue =
    .name = Itération suivante
    .description = Passer à l’itération suivante de la boucle englobante la plus proche.

action-and =
    .name = Attendre toutes les actions
    .description = Démarrer les entrées en parallèle et attendre que toutes réussissent.

action-and-inputs =
    .name = Entrées
    .description = Les actions qui doivent se terminer.

action-or =
    .name = Attendre l’une des actions
    .description = Démarrer les entrées en parallèle et exécuter la branche de la première qui réussit.

action-or-inputs =
    .name = Entrées
    .description = Les actions dont la fin est surveillée.

action-if =
    .name = Si
    .description = Choisir une branche selon qu’une valeur est vraie ou fausse.

action-if-value =
    .name = Valeur
    .description = La valeur à évaluer. L’exécution suit la branche vraie ou fausse selon la conversion de cette valeur en booléen.

action-switch =
    .name = Selon
    .description = Choisir une branche selon le cas auquel correspond une valeur.

action-switch-value =
    .name = Valeur
    .description = La valeur à comparer à chaque cas. L’exécution suit la branche correspondante ou la branche par défaut si aucun cas ne correspond.

action-switch-cases =
    .name = Cas
    .description = Donnez à chaque branche un nom et une expression JS/TS. Le premier cas correspondant est exécuté.

parameter-section-advanced = Avancé
parameter-section-timing = Temporisation

action-group-timeout =
    .name = { action-timeout.name }
    .description = Durée maximale de l’ensemble du groupe. Les délais des entrées peuvent aussi déclencher la branche de dépassement du délai même si ce champ est vide.
    .placeholder = Aucun délai global

action-timeout =
    .input-description = Durée maximale de cette attente. Si le délai expire, le groupe expire immédiatement lorsqu’il exige toutes les entrées. S’il suffit d’une entrée, les autres attentes continuent. Si le groupe entier expire, le script suit la branche de dépassement du délai.
    .name = Délai maximal
    .description = La durée maximale d’exécution de cette action avant de poursuivre par la branche de dépassement du délai.
    .placeholder = Aucun délai maximal

summary-input-count = { $value ->
    [one] { $value } entrée
   *[other] { $value } entrées
}

summary-pair = { $first } · { $second }
summary-default = { $value } (par défaut)
summary-expression = = { $value }
summary-quoted-text = « { $value } »
summary-destination = → { $value }
summary-clipboard = Presse-papiers { $value }
summary-coordinates = ({ $x }, { $y })
summary-at = En { $value }
summary-offset = Décalage { $value }
summary-position = Position { $value }
summary-position-with-mode = Position { $position } (relative { $mode })
summary-last-button = Dernier bouton enfoncé
summary-click-count = ×{ $value }
summary-true = Vrai
summary-false = Faux
summary-repeat-count = { $value } fois
summary-minimum = Min. { $value }
summary-maximum = Max. { $value }
summary-length = Longueur { $value }
summary-percent = { $value } %

action-pause-before =
    .name = Pause avant
    .description = Durée de la pause avant l’exécution de l’action.
    .placeholder = Aucune pause

action-pause-after =
    .name = Pause après
    .description = Durée de la pause après l’exécution de l’action.
    .placeholder = { action-pause-before.placeholder }

summary-array-items = { $value ->
    [one] { $value } élément
   *[other] { $value } éléments
    }

ai-any-connection = Toute connexion
ai-cloud-connection = Toute connexion cloud
ai-local-connection = Toute connexion locale
ai-provider-connection = Tout compte { $value }

action-generate-text =
    .name = Générer du texte
    .description = Envoyer une demande à un fournisseur d’IA et stocker sa réponse. Des frais peuvent s’appliquer.

action-generate-number =
    .name = Générer un nombre
    .description = Demander un seul nombre à un fournisseur d’IA. L’action échoue si la réponse contient une unité ou du texte. Des frais peuvent s’appliquer.

action-generate-json =
    .name = Générer du JSON
    .description = Demander une seule valeur JSON à un fournisseur d’IA. Des frais peuvent s’appliquer.

action-generate-json-result =
    .name = Résultat
    .description = La variable qui reçoit la valeur décodée (objet, tableau, nombre, chaîne de caractères, booléen ou null).

action-generate-json-schema =
    .name = Schéma JSON
    .description = Schéma autonome facultatif (Draft 2020-12). Actiona l’envoie au modèle et vérifie le résultat localement.
    .placeholder = Toute valeur JSON

action-generate-json-native-schema =
    .name = Sortie structurée native
    .description = Envoyer un schéma de type objet via l’API de sortie structurée du fournisseur. La demande peut échouer si le modèle ne prend pas en charge cette fonctionnalité.

action-generate-image =
    .name = Générer une image
    .description = Demander une image à OpenAI, Gemini ou xAI. La requête peut être facturée.

action-generate-image-result =
    .name = Résultat
    .description = La variable qui reçoit l’image générée. Un script peut l’enregistrer ou la modifier.

action-generate-image-aspect-ratio =
    .name = Format
    .description = Les proportions souhaitées. Les dimensions exactes dépendent du fournisseur.

enum-image-aspect-ratio =
    .square = Carré (1:1)
    .landscape = Paysage (3:2)
    .portrait = Portrait (2:3)
    .wide = Écran large (16:9)
    .tall = Mobile (9:16)
    .classic = Classique (4:3)
    .vertical = Vertical (3:4)
    .ultrawide = Panoramique (21:9)

action-generate-image-size =
    .name = Taille
    .description = OpenAI accepte auto ou des dimensions en pixels comme 1536x1024, prioritaires sur le format. Gemini accepte 512, 1K, 2K ou 4K. xAI accepte 1K ou 2K.
    .placeholder = Par défaut

action-generate-image-quality =
    .name = Qualité
    .description = OpenAI accepte auto, low, medium, high, xhigh ou max selon le modèle. Les modèles xAI compatibles acceptent auto, low ou medium. Laisser vide pour Gemini.
    .placeholder = Par défaut

action-generate-connection =
    .name = Connexion
    .description = Utiliser une connexion IA enregistrée. Seule la sélection figure dans le script.

action-generate-model =
    .name = Modèle
    .description = Choisir un modèle ou saisir son identifiant. Le choix d’un modèle du catalogue public sélectionne aussi son fournisseur.
    .placeholder = Modèle de la connexion

action-generate-prompt =
    .name = Demande
    .description = La tâche et les données à envoyer au fournisseur. Ne pas inclure de secrets.

action-generate-text-result =
    .name = Résultat
    .description = La variable qui reçoit le texte généré.

action-generate-number-result =
    .name = Résultat
    .description = La variable qui reçoit le nombre. Vous pouvez l’utiliser directement dans des calculs.

action-generate-system-instructions =
    .name = Instructions système
    .description = Les consignes de réponse, comme le rôle, le ton ou le format de sortie.
    .placeholder = Aucune consigne supplémentaire

action-generate-temperature =
    .name = Température
    .description = Une valeur basse favorise des formulations prévisibles. Certains modèles ne prennent pas en charge ce réglage.
    .placeholder = Valeur par défaut du fournisseur

action-generate-metadata =
    .name = Métadonnées
    .description = Variable facultative pour le fournisseur, le modèle, l’identifiant de réponse, la durée, le nombre de jetons et le coût estimé en dollars américains si disponible.

action-generate-max-output-tokens =
    .name = Nombre maximal de jetons
    .description = Limiter la longueur de la réponse en jetons. Sans valeur, Claude utilise 4 096 jetons.
    .placeholder = Valeur par défaut du fournisseur

action-show =
    .name = Afficher
    .description = Afficher une image ou du texte et attendre la fermeture de la fenêtre.

action-show-value =
    .name = Valeur
    .description = Une expression évaluée une seule fois. Le zoom est disponible pour les images. Les autres valeurs apparaissent sous forme de texte sélectionnable.

action-show-title =
    .name = Titre
    .description = Titre facultatif de la fenêtre.
    .placeholder = Actiona
