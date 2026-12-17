// What stands for the program: it answers with what the real one gave
// (`ANSWERS`, written by a test of app/src/window), and notes what it is asked.
const copy = x => JSON.parse(JSON.stringify(x));
const place = id => ANSWERS.mails.findIndex(m => m.id.uid === id.uid && m.id.folder === id.folder);
let drafts = [];
window.asked = [];
const COMMANDS = {
    setup: () => ANSWERS.setup,
    folders: () => ANSWERS.folders,
    mails: ({ source }) => source === 'Drafts' ? [] : source === 'Starred' ? ANSWERS.mails.filter(m => m.flags.starred) : source.Folder ? ANSWERS.mails.filter(m => m.id.account === source.Folder.account) : ANSWERS.mails,
    drafts: () => drafts,
    read: ({ id }) => ({ ...(ANSWERS.read[place(id)] ?? ANSWERS.read[0]), mail: { ...(ANSWERS.read[place(id)] ?? ANSWERS.read[0]).mail, envelope: ANSWERS.mails[place(id)] } }),
    act: ({ id, action }) => {
        const mail = ANSWERS.mails[place(id)];
        if (action.Seen !== undefined) mail.flags.seen = action.Seen;
        else if (action.Star !== undefined) mail.flags.starred = action.Star;
        else ANSWERS.mails.splice(place(id), 1);
    },
    reply: () => ANSWERS.reply,
    new_draft: () => ANSWERS.new_draft,
    attach: () => ['/tmp/note.txt'],
    save_draft: ({ draft }) => { drafts = [{ file: 'one.org', draft }]; return 'one.org'; },
    send: () => { if (window.refuse) throw { key: 'error_network', detail: 'down' }; drafts = []; },
    set_settings: ({ settings }) => { ANSWERS.setup.settings = settings; },
    set_keybindings: ({ keybindings }) => { ANSWERS.setup.keybindings = keybindings; },
    set_theme: ({ css }) => { ANSWERS.setup.theme = css; },
    edit_file: () => '/tmp/settings.yaml',
    reload: () => { const changed = !!ANSWERS.reloaded; ANSWERS.reloaded = false; return changed; },
    suggest_account: ({ email }) => ({ sure: !email.includes('unknown'), account: { ...ANSWERS.setup.accounts[0], ...ANSWERS.account, name: email, email, imap: { host: 'imap.found.org', port: 993, security: 'tls' }, smtp: { host: 'smtp.found.org', port: 587, security: 'starttls' } } }),
    save_account: ({ account, password }) => { if (password !== 'secret') throw { key: 'error_login', detail: 'no' }; ANSWERS.setup.accounts.push(account); },
};
window.__TAURI__ = {
    event: { listen: async (_, then) => { window.tell = payload => then({ payload }); } },
    core: {
        invoke: async (cmd, args) => {
            window.asked.push([cmd, copy(args)]);
            await new Promise(done => setTimeout(done, 5));
            return copy(COMMANDS[cmd]?.(args) ?? null);
        },
    },
};
window.wasAsked = (cmd, test = () => true) => window.asked.some(([c, args]) => c === cmd && test(args));
