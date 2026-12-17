// Three accounts with mails of every sort, as someone's mailbox would be.
(() => {
    const now = Math.floor(Date.UTC(2026, 11, 17, 10, 24) / 1000);
    const account = ANSWERS.setup.accounts[0];
    ANSWERS.setup.accounts = ['Perso', 'Atelier', 'Association'].map((name, i) => ({ ...account, name, email: ['camille@example.org', 'camille@atelier.example', 'bureau@velos.example'][i] }));
    ANSWERS.folders = ANSWERS.setup.accounts.flatMap(({ name }, i) => [['INBOX', 'inbox', [3, 2, 1][i]], ['Archives', 'archive', 0], ['Envoyés', 'sent', 0], ['Corbeille', 'trash', 0], ['Indésirables', 'junk', 0]]
        .map(([n, kind, unread]) => ({ account: name, name: n, label: n, kind, unread })));
    ANSWERS.folders.push(...['Catalogue', 'Catalogue/Images', 'Factures'].map(n => ({ account: 'Atelier', name: n, label: n, kind: 'other', unread: 0 })));
    const mails = [
        [0, 'Inès Marchal', 'Le week-end du 10 janvier', 'On peut prendre le train de 8 h 12, il reste des places. Je réserve pour quatre ?', 12, 'u', 'w'],
        [1, 'Studio Kerven', 'Maquette du catalogue, deuxième version', 'Voici la deuxième version, avec les corrections de mardi. Les pages 8 à 14 ont changé.', 41, 'ua'],
        [2, 'Mairie, service des associations', 'Salle du 23 janvier', 'La salle est réservée de 18 h à 22 h. Merci de rendre les clés le lendemain matin.', 95, 'u'],
        [0, 'Paul Rivière', 'Re: Le week-end du 10 janvier', 'Parfait pour moi, j’apporte les cartes.', 130, '', 'w'],
        [1, 'Comptabilité', 'Facture 2026-118', 'La facture de décembre est en pièce jointe. Règlement à trente jours.', 190, 'ua'],
        [0, 'Librairie Les Oiseaux', 'Votre commande est arrivée', 'Elle vous attend au comptoir jusqu’au 31 décembre.', 260, 'us'],
        [0, 'Inès Marchal', 'Le week-end du 10 janvier', 'Une idée : la maison est libre ce week-end-là.', 1500, '', 'w'],
        [2, 'Jonas Petit', 'Atelier de réparation', 'Nous étions douze samedi, il manque des rustines et une pompe.', 1700, 'r'],
        [1, 'Anaïs Gautier', 'Planning de janvier', 'Je t’envoie le planning, dis-moi si la semaine du 18 te convient.', 2900, 's'],
        [0, 'Théo Lambert', 'Photos de dimanche', 'Les voici, les meilleures sont à la fin.', 4300, 'a'],
        [1, 'Imprimerie du Canal', 'Devis pour 500 exemplaires', 'Le devis tient compte du papier recyclé que vous demandiez.', 5800, ''],
        [2, 'Trésorière', 'Comptes de l’année', 'Les comptes sont à jour, il reste trois cotisations à relancer.', 7200, ''],
    ];
    const template = ANSWERS.mails[0];
    ANSWERS.mails = mails.map(([a, name, subject, extract, minutes, marks, thread], i) => ({
        ...template, id: { account: ANSWERS.setup.accounts[a].name, folder: 'INBOX', uid: i + 1 }, message_id: `d${i}`, references: thread ? ['week-end'] : [],
        from: { name, email: 'a@example.org' }, to: [{ name: 'Camille', email: ANSWERS.setup.accounts[a].email }], cc: [], subject, extract, date: now - minutes * 60,
        tags: { 1: ['Catalogue'], 4: ['Factures', 'Catalogue'], 8: ['Catalogue'] }[i] ?? [],
        flags: { seen: !marks.includes('u'), starred: marks.includes('s'), answered: marks.includes('r') }, has_attachments: marks.includes('a'),
    }));
    ANSWERS.mails.push({ ...ANSWERS.mails[9], id: { account: 'Perso', folder: 'Indésirables', uid: 90 }, message_id: 'junk', subject: 'Votre colis', date: now });
    const read = ANSWERS.read[0];
    const text = 'Bonjour Camille,\n\nOn peut prendre le train de 8 h 12, il reste des places. Je réserve pour quatre ? Paul apporte les cartes, et la maison est libre du vendredi soir au lundi matin.\n\nLes horaires sont sur https://example.org/trains si tu veux comparer.\n\nÀ bientôt,\nInès';
    ANSWERS.read = [{ thread: ANSWERS.mails.filter(m => m.references.length).reverse(), mail: { ...read.mail, text, html: null, blocked_images: false, attachments: [{ index: 0, name: 'horaires.pdf', mime: 'application/pdf', size: 84213 }] } }];
    ANSWERS.reloaded = true;
})();
