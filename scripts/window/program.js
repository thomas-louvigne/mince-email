// What stands for the program: it answers with what the real one gave
// (`ANSWERS`, written by a test of app/src/window), and notes what it is asked.
const copy = x => JSON.parse(JSON.stringify(x));
const place = id => ANSWERS.mails.findIndex(m => m.id.uid === id.uid && m.id.folder === id.folder);
let drafts = [];
const done = [];
let cards = { server: { url: '', login: '' }, books: [], all: [] };
const contact = ([first, last, organization, emails, phones, note, labels = []], i) => ({
    id: { book: 'b1', href: `c${i}` }, name: `${first} ${last}`.trim(), first, last, organization, birthday: '', note, labels, addresses: i ? [] : [{ kind: 'home', value: '12 rue des Lilas\n69001 Lyon' }],
    emails: emails.map((value, n) => ({ kind: n ? 'work' : 'home', value })), phones: phones.map(value => ({ kind: 'cell', value })),
});
const CARDS = [
    ['Anaïs', 'Gautier', 'Atelier Kerven', ['anais@example.org', 'a.gautier@kerven.example'], ['+33 6 12 34 56 78'], 'Planning de janvier à confirmer.', ['Équipe', 'Vélo']],
    ['Inès', 'Marchal', '', ['ines@example.org'], [], '', ['Équipe']], ['Jonas', 'Petit', 'Vélos solidaires', ['jonas@velos.example'], ['01 23 45 67 89'], ''], ['', '', 'Mairie', [], ['04 00 00 00 00'], ''],
];
window.asked = [];
window.rules = '# Mine\n';
// The tests of the program leave no time to take a mail back: the window shows it
ANSWERS.setup.settings.undo_send_seconds = 10;
const COMMANDS = {
    setup: () => ANSWERS.setup,
    folders: () => ANSWERS.folders,
    mails: ({ source }) => window.unreadable ? (() => { throw { key: 'error_storage', detail: '' }; })() : source?.Search === 'zzz' ? [] : source === 'Drafts' ? [] : source === 'Starred' ? ANSWERS.mails.filter(m => m.flags.starred) : source.Folder ? ANSWERS.mails.filter(m => m.id.account === source.Folder.account && (m.id.folder === 'Indésirables') === (source.Folder.name === 'Indésirables')) : ANSWERS.mails.filter(m => m.id.folder !== 'Indésirables'),
    drafts: () => drafts,
    read: ({ id }) => ({ ...(ANSWERS.read[place(id)] ?? ANSWERS.read[0]), mail: { ...(ANSWERS.read[place(id)] ?? ANSWERS.read[0]).mail, envelope: ANSWERS.mails[place(id)] } }),
    act: ({ ids, action }) => {
        done.push(copy(ANSWERS.mails));
        for (const id of ids) {
            const mail = ANSWERS.mails[place(id)];
            if (action.Seen !== undefined) mail.flags.seen = action.Seen;
            else if (action.Star !== undefined) mail.flags.starred = action.Star;
            else if (action.Tag) mail.tags = [...mail.tags.filter(t => t !== action.Tag[0]), ...(action.Tag[1] ? [action.Tag[0]] : [])];
            else ANSWERS.mails.splice(place(id), 1);
        }
        return true;
    },
    mark_read: ({ id }) => { ANSWERS.mails[place(id)].flags.seen = true; },
    mark_all: ({ account, name, read }) => { const of = ANSWERS.mails.filter(m => m.id.account === account && m.flags.seen !== read); of.forEach(m => { m.flags.seen = read; }); return [of.length, of.length > 0]; },
    apply_rules: () => [2, true],
    undo: () => { if (!done.length) return null; const now = ANSWERS.mails; ANSWERS.mails = done.pop(); return { key: 'undone', mails: ANSWERS.mails.filter(m => !now.some(n => n.id.uid === m.id.uid && n.id.folder === m.id.folder)).map(m => m.id) }; },
    reply: () => ANSWERS.reply,
    new_draft: () => ANSWERS.new_draft,
    choose_folder: () => window.giveUp ? null : '/tmp/Chosen',
    save_attachments: ({ index, dir }) => (index === null ? [0, 1] : [index]).map(i => `${dir}/${i}.pdf`),
    always_show_images: ({ id }) => { const sender = ANSWERS.mails[place(id)].from.email; ANSWERS.setup.settings.image_senders.push(sender); return sender; },
    show_in_folder: () => null,
    preview_attachment: ({ index }) => { if (index === 1) throw { key: 'no_preview', detail: '' }; return window.lateNow ? new Promise(then => setTimeout(() => then(ANSWERS.page), 100)) : ANSWERS.page; },
    preview_file: ({ path }) => { if (path.includes('wrong')) throw { key: 'no_preview', detail: '' }; return [ANSWERS.page, 600, 1200]; },
    attach: () => [ANSWERS.image ? '/tmp/pic.png' : '/tmp/note.txt'],
    save_draft: ({ draft }) => { drafts = [{ file: 'one.org', draft }]; return 'one.org'; },
    send: () => { if (window.refuse) throw { key: 'error_network', detail: 'down' }; if (window.takeBack) return false; drafts = []; return window.slow ? new Promise(then => setTimeout(() => then(true), 2500)) : true; },
    set_settings: ({ settings }) => { ANSWERS.setup.settings = settings; },
    set_keybindings: ({ keybindings }) => { ANSWERS.setup.keybindings = keybindings; },
    set_theme: ({ css }) => { ANSWERS.setup.theme = css; },
    edit_file: ({ which }) => which === 'Rules' ? ['rules.yaml', window.rules] : [`${which.toLowerCase()}.yaml`, 'beside: true\n'],
    save_file: ({ which, was, text }) => { if (which === 'Rules') { if (was !== window.rules) throw { key: 'error_file_changed', detail: '' }; window.rules = text; return; } if (text.includes('[')) throw { key: 'error_storage', detail: 'line 1' }; },
    reload: () => { const changed = !!ANSWERS.reloaded; ANSWERS.reloaded = false; return changed; },
    suggest_account: ({ email }) => ({ sure: !email.includes('unknown'), account: { ...ANSWERS.setup.accounts[0], ...ANSWERS.account, name: email, email, imap: { host: 'imap.found.org', port: 993, security: 'tls' }, smtp: { host: 'smtp.found.org', port: 587, security: 'starttls' } } }),
    create_folder: ({ account, name }) => { ANSWERS.folders.push({ account, name, label: name, kind: 'other', unread: 0 }); },
    rename_folder: ({ account, name, new: to }) => { const f = ANSWERS.folders.find(f => f.account === account && f.name === name); f.name = f.label = name.replace(/[^/]*$/, to); return f.name; },
    move_folder: ({ account, name, into }) => { const f = ANSWERS.folders.find(f => f.account === account && f.name === name); f.name = f.label = (into ? into + '/' : '') + name.split('/').pop(); return f.name; },
    delete_folder: ({ account, name }) => { ANSWERS.folders = ANSWERS.folders.filter(f => f.account !== account || f.name !== name); },
    find_contacts: () => { if (window.noContacts) throw { key: 'error_login', detail: '' }; return null; },
    contacts: () => cards,
    connect_contacts: ({ server, password }) => {
        if (!server.url) cards = { server, books: [], all: [] };
        else if (password !== 'secret') throw { key: 'error_login', detail: '' };
        else cards = { server, books: [{ url: 'b1', name: 'Perso', writable: true }, { url: 'b2', name: 'Équipe', writable: true }], all: CARDS.map(contact) };
        ANSWERS.setup.settings.contacts = server;
        return cards.all.length;
    },
    save_contact: ({ id, book, typed }) => {
        const { nickname, job, birthday, places } = typed, websites = typed.websites.split(', ').filter(w => w).map(value => ({ kind: '', value }));
        const saved = { ...contact([typed.first, typed.last, typed.organization, typed.emails.split(', ').filter(e => e), typed.phones.split(', ').filter(p => p), typed.note, typed.labels.split(', ').filter(l => l)], 9), id: id ?? { book, href: 'new' }, nickname, job, birthday, websites, places, addresses: places.map(p => ({ kind: '', value: [p.street, p.code, p.city, p.region, p.country].filter(v => v).join(', ') })) };
        cards.all = [...cards.all.filter(c => c.id.href !== saved.id.href), saved].sort((a, b) => (a.name || a.organization).localeCompare(b.name || b.organization));
        return saved.id;
    },
    choose_import: () => ({ path: '/tmp/google.csv', count: 3, without: 1 }),
    import_contacts: ({ replace }) => ({ added: 3, removed: replace ? 4 : 0, backup: replace ? '/tmp/before.vcf' : '' }),
    delete_contact: ({ id }) => { cards.all = cards.all.filter(c => c.id.href !== id.href); },
    save_signature: ({ was, name, text }) => {
        const all = ANSWERS.setup.signatures ?? [], file = `${name}.txt`;
        if (!all.length) ANSWERS.setup.settings.signature = file;
        ANSWERS.setup.signatures = [...all.filter(s => s.file !== was), { file, text }];
        return file;
    },
    delete_signature: ({ file }) => { ANSWERS.setup.signatures = ANSWERS.setup.signatures.filter(s => s.file !== file); },
    test_account: ({ password }) => { if (password !== 'secret') throw { key: 'error_login', detail: 'no' }; },
    test_contacts: ({ password }) => { if (password !== 'secret') throw { key: 'error_login', detail: 'no' }; },
    save_account: ({ was, account, password }) => { const all = ANSWERS.setup.accounts, at = all.findIndex(a => a.name === was); if (at < 0 && password !== 'secret') throw { key: 'error_login', detail: 'no' }; all.splice(at < 0 ? all.length : at, 1, account); },
};
window.__TAURI__ = {
    event: { listen: async (_, then) => { window.tell = payload => then({ payload }); } },
    core: {
        invoke: async (cmd, args) => {
            window.asked.push([cmd, copy(args)]);
            await new Promise(done => setTimeout(done, 5));
            return copy(await COMMANDS[cmd]?.(args) ?? null);
        },
    },
};
window.wasAsked = (cmd, test = () => true) => window.asked.some(([c, args]) => c === cmd && test(args));
