// What a user does in the window, by the keyboard and the mouse.
import { firstAccount } from './accounts.mjs';
import { attachments } from './attachments.mjs';
import { signatures } from './signatures.mjs';
import { triage } from './triage.mjs';
const TEXT = "document.querySelector('.edit-layer').value";

export default async function steps(b) {
    await b.check('the mails are listed', "document.querySelectorAll('.mails .line').length === 2");
    await b.shot('start');

    // Read
    await b.key('ArrowDown');
    await b.key('Enter');
    await b.check('a mail opens', "document.querySelector('.reader h1')?.textContent === 'All'");
    await b.check('it is marked read', "wasAsked('mark_read')");
    await b.check('nothing of it runs', "(() => { const m = document.querySelector('.mail').shadowRoot; return m.textContent.includes('Hello') && !m.querySelector('script, iframe, [onclick]') })()");
    await b.check('its remote images are blocked', "!document.querySelector('.mail').shadowRoot.innerHTML.includes('tracker') && !!document.querySelector('.notice')");
    await b.shot('read');
    await b.click('.notice button:last-child');
    await b.check('the images of the sender from now on', "wasAsked('always_show_images') && wasAsked('read', a => a.images) && document.querySelector('.status').textContent.includes('ann@x.org')");
    await b.js('window.asked.length = 0');
    await b.shot('images-always');
    await b.click('.notice button');
    await b.check('they are asked for', "wasAsked('read', a => a.images)");
    await b.js("Object.assign(ANSWERS.setup.keybindings.tables.mail, { next_mail: ['n', 'ArrowDown'], previous_mail: ['p', 'ArrowUp'] }); ANSWERS.reloaded = true; window.dispatchEvent(new Event('focus'))");
    await b.sleep(200);
    await b.key('p');
    await b.check('the mail above is read', "document.querySelector('.reader h1')?.textContent === 'Lunch'");
    await b.key('ArrowDown');
    await b.sleep(200);
    await b.check('the arrows stay on it', "document.querySelector('.reader h1')?.textContent === 'Lunch'");
    await b.key('n');
    await b.check('the mail below is read', "document.querySelector('.reader h1')?.textContent === 'All'");
    await attachments(b);

    await b.key('shift+F5');
    await b.check('a new version is looked for', "wasAsked('new_version')");

    // Answer
    await b.key('ctrl+r');
    await b.check('the answer is in the editor', "document.activeElement.className === 'edit-layer'");
    await b.key('ctrl+Home');
    await b.type('# Hi');
    await b.key('Enter');
    await b.type('so bold');
    for (let i = 0; i < 4; i++) await b.key('shift+ArrowLeft');
    await b.key('ctrl+b');
    await b.check('bold', `${TEXT}.startsWith('# Hi\\nso **bold**')`);
    await b.check('the colours lie over the same text', `[...document.querySelectorAll('.ln')].map(l => l.textContent).join('\\n') === ${TEXT}`);
    await b.shot('write');
    await b.key('ctrl+z');
    await b.check('undone', `${TEXT}.startsWith('# Hi\\nso bold')`);
    await b.js("(() => { const t = document.activeElement; t.setRangeText('é', 0, 0, 'end'); t.dispatchEvent(new InputEvent('input', { bubbles: true })) })()");
    await b.check('a composed letter is kept', `${TEXT}.startsWith('é# Hi')`);
    await b.js(`(() => { const t = document.activeElement; t.setRangeText(('word '.repeat(60) + '\\n').repeat(40), 0, 0, 'end'); t.dispatchEvent(new InputEvent('input', { bubbles: true })) })()`);
    await b.check('a long text wraps the same in both layers', "(() => { const a = document.querySelector('.edit-layer'), h = document.querySelector('.hl-layer'); return Math.abs(a.scrollHeight - h.offsetHeight) <= 1 })()");
    await b.key('ctrl+End');
    await b.check('the cursor stays in view', "(() => { const c = document.querySelector('.caret').getBoundingClientRect(), e = document.querySelector('.editor').getBoundingClientRect(); return c.top >= e.top && c.bottom <= e.bottom })()");
    await b.key('ctrl+k');
    await b.type('attach');
    await b.shot('commands');
    await b.key('Enter');
    await b.check('a command run by its name', "document.querySelector('.attached')?.textContent.includes('note.txt')");
    await b.js('window.takeBack = true');
    await b.key('ctrl+Enter');
    await b.check('a mail taken back is written again', "!!document.querySelector('.compose') && document.querySelector('.status').textContent.includes('was not sent')");
    await b.js('window.takeBack = false; window.refuse = true');
    await b.key('ctrl+Enter');
    await b.check('a mail that can not leave comes back', "!!document.querySelector('.compose') && !!document.querySelector('.status.error')");
    await b.js('window.refuse = false; window.slow = true');
    await b.key('ctrl+Enter');
    await b.sleep(200);
    await b.js("window.left = () => +document.querySelector('.leaving').textContent.match(/\\d+/)[0]; window.first = window.left()");
    await b.sleep(1300);
    await b.check('the seconds go down before it leaves', "window.left() < window.first && !!document.querySelector('.toast button')");
    await b.js('window.slow = false');
    await b.sleep(1500);
    await b.check('sent', "!document.querySelector('.compose') && wasAsked('send', a => a.draft.body.includes('so bold'))");

    // The parts, one after the other
    for (let i = 0; i < 6; i++) await b.key('F6');
    await b.js("document.querySelectorAll('.entries > .entry')[1].click()");
    await b.check('the drafts', "document.querySelectorAll('.mails .line').length === 0");
    await b.js("[...document.querySelectorAll('.entry')].find(e => e.textContent.includes('Inbox')).click()");
    await b.check('back to the inbox', "document.querySelectorAll('.mails .line').length === 2");

    // Settings
    await b.key('ctrl+,');
    await b.check('the settings', "!!document.querySelector('.settings') && !document.querySelector('dialog')");
    for (const [n, name] of ['accounts', 'options', 'shortcuts', 'frames', 'themes', 'signatures'].entries()) { await b.click(`.tabs button:nth-child(${n + 1})`); await b.shot(`settings-${name}`); }
    await b.click('.tabs button:nth-child(3)');
    await b.click('.key');
    await b.key('F7');
    await b.key('Enter');
    await b.check('a shortcut changed', "wasAsked('set_keybindings', a => a.keybindings.tables.app.compose[0] === 'F7')");
    await b.click('.key + .tool + .key');
    await b.key('F4');
    await b.key('Enter');
    await b.check('a second shortcut beside it', "wasAsked('set_keybindings', a => a.keybindings.tables.app.compose[1] === 'F4')");
    await b.click('.key');
    await b.key('ctrl+k');
    await b.key('Enter');
    await b.check('one already taken is refused', "!!document.querySelector('.status.error')");
    // No Enter: a click on the next one keeps it, and the next one takes its keys
    await b.click('.option:nth-of-type(3) .key');
    await b.key('F2');
    await b.click('.option:nth-of-type(4) .key');
    await b.sleep(200);
    await b.key('F10');
    await b.click('.panel .wide');
    await b.check('kept by a click elsewhere', "wasAsked('set_keybindings', a => a.keybindings.tables.app.search[0] === 'F2') && wasAsked('set_keybindings', a => a.keybindings.tables.app.command_list[0] === 'F10') && !document.querySelector('.key.waiting')");
    await b.click('.option:nth-of-type(3) .key');
    await b.key('F4');
    await b.key('Escape');
    await b.check('given up by Escape', "!document.querySelector('.key.waiting') && document.querySelector('.option:nth-of-type(3) .key').textContent === 'F2'");
    await b.click('.key');
    await b.click('.tab.front .tool');
    await b.check('closed while it waited for a key', "!document.querySelector('.settings')");
    await b.key('F7');
    await b.check('the new shortcut works', "!!document.querySelector('.compose')");

    // Vi
    await b.js("ANSWERS.setup.keybindings.base = 'vi'; ANSWERS.setup.keybindings.tables.vi = { vi_insert: ['i'], vi_delete_char: ['x'], vi_left: ['h'] }; tell('Closing')");
    await b.check('asked to close, what is written is saved', "wasAsked('quit')");
    await b.key('ctrl+,');
    await b.click('.tabs button:nth-child(2)');
    await b.click('.option input[type=checkbox]');
    await b.key('Escape');
    await b.click('.edit-layer');
    await b.key('Escape');
    await b.type('iabc');
    await b.key('Escape');
    await b.type('x');
    await b.check('vi writes and deletes', `${TEXT}.startsWith('ab') && !${TEXT}.includes('c')`);
    await b.shot('vi');

    // Several accounts, read together or one by one
    await b.key('Escape');
    await b.js("ANSWERS.setup.settings.language = 'fr'; tell('Closing')");
    await b.demo();
    await b.js("window.dispatchEvent(new Event('focus'))");
    await b.check('files changed by hand are read again', "document.querySelectorAll('.account').length === 3");
    await b.js("document.querySelector('.compose .tool.end')?.click()");
    await b.js("document.querySelector('.entries > .entry').click()");
    await b.check('every inbox in one list', "document.querySelectorAll('.mails .line').length === 10 && document.querySelectorAll('.track').length === 3");
    await b.click('.line:first-of-type .fold');
    await b.check('a conversation unfolds', "document.querySelectorAll('.line.inside').length === 2 && document.querySelectorAll('.fold[aria-expanded=true]').length === 1");
    await b.shot('unfolded');
    await b.click('.line:first-of-type .fold');
    await b.check('then folds', "!document.querySelector('.line.inside')");
    await b.click('.line:first-of-type .fold');
    await b.click('.line .what');
    await b.check('a mail opens with its conversation', "document.querySelectorAll('.stops .entry').length === 3");
    await b.shot('accounts');
    await b.click('.pills button:nth-child(3)');
    await b.check('one account alone', "document.querySelectorAll('.mails .line').length === 4 && document.querySelectorAll('.track').length === 1");
    await b.click('.pills button');

    // An address redirected to another account: it sends through its own server
    await b.key('ctrl+,');
    await b.click('.settings button.main + button');
    const ARRIVES = "[...document.querySelectorAll('.settings form select')].find(s => [...s.options].some(o => o.value === 'Perso'))";
    await b.check('an account that only sends has no IMAP server', `${ARRIVES}.value === ANSWERS.setup.accounts[0].name && document.querySelector('.settings details').open && document.querySelectorAll('.settings details input').length === 3`);
    await b.shot('only-sends');
    await b.js("document.querySelector('.settings form .toolbar button[type=button]').click()");
    await b.key('ctrl+w');

    // Several mails at once
    const LINES = "document.querySelectorAll('.mails .line').length";
    await b.key('Home');
    await b.js("window.lines = document.querySelectorAll('.mails .line').length");
    await b.click('.line:nth-of-type(5) .pick');
    await b.js("document.querySelectorAll('.line')[6].querySelector('.what').dispatchEvent(new MouseEvent('click', { bubbles: true, shiftKey: true }))");
    await b.check('three lines selected', "document.querySelectorAll('.line.picked').length === 3 && document.querySelector('.selection strong').textContent.startsWith('3 ')");
    await b.shot('selection');
    await b.key('l');
    await b.type('Catalogue');
    await b.shot('tag-choice');
    await b.key('Enter');
    await b.check('a tag put on all of them', "wasAsked('act', a => a.action.Tag?.[0] === 'Catalogue' && a.action.Tag[1] && a.ids.length === 3) && document.querySelectorAll('.line.picked .labels:has(+ .date) .tag').length >= 3");
    await b.key('a');
    await b.check('gone from the list at once', `${LINES} === window.lines - 3 && !document.querySelector('.selection')`);
    await b.shot('undo');
    await b.click('.toast button');
    await b.check('back by the button of the toast', `wasAsked('undo') && ${LINES} === window.lines`);
    await b.key('x');
    await b.key('x');
    await b.check('selected by the keyboard', "document.querySelectorAll('.line.picked').length === 2");
    await b.key('Escape');
    await b.check('no longer', "!document.querySelector('.line.picked') && !document.querySelector('.selection')");
    await b.js("document.querySelectorAll('.line')[5].querySelector('.what').click()");
    await b.check('the tags of a mail', "document.querySelectorAll('.reader .tag').length > 0");
    await b.shot('tags');
    await b.js("window.was = document.querySelector('.reader h1').textContent");
    await b.key('a');
    await b.check('the next mail takes its place', "document.querySelector('.reader h1') && document.querySelector('.reader h1').textContent !== window.was");
    await b.key('ctrl+z');
    await b.check('undone by the keyboard', `${LINES} === window.lines`);
    await b.key('ctrl+shift+f');
    await b.shot('search');
    await b.key('Escape');

    await triage(b);
    await sorting(b);
    await writing(b);
    await contacts(b);
    await signatures(b);

    // A mail in a tab of its own
    await b.js("[...document.querySelectorAll('.line')].slice(1, 3).forEach(l => l.dispatchEvent(new MouseEvent('click', { bubbles: true, ctrlKey: true })))");
    await b.check('Ctrl and a click open tabs behind', "document.querySelectorAll('.tab').length === 3 && !!document.querySelector('.mails')");
    await b.key('ctrl+Tab');
    await b.check('a tab shows its mail alone', "!document.querySelector('.mails') && document.querySelector('.reader h1').textContent === document.querySelector('.tab.front span').textContent");
    await b.click('.reader .back');
    await b.check('back to the list, the tab still there', "!!document.querySelector('.mails') && document.querySelectorAll('.tab').length === 3 && document.activeElement.classList.contains('mails')");
    await b.key('ctrl+Tab');
    await b.key('ctrl+r');
    await b.check('the answer opens', "document.activeElement.matches('.edit-layer')");
    // Nothing has the keyboard, as before the text has it: no shortcut takes the letters
    await b.js('document.activeElement.blur()');
    await b.type('ikept');
    await b.click('.tab:first-child [role=tab]');
    await b.check('the mailbox keeps its own mail', "!!document.querySelector('.mails') && !!document.querySelector('.reader') && !document.querySelector('.compose')");
    await b.click('.tab:nth-child(2) [role=tab]');
    await b.check('what is written waits in its tab', `${TEXT}.startsWith('kept')`);
    await b.shot('tabs');
    await b.click('.tab.front .tool');
    await b.check('closed', "document.querySelectorAll('.tab').length === 2 && !document.querySelector('.compose')");
    await b.click('.tab:nth-child(2) .tool');

    // Two columns: the list and the mail take turns
    await b.key('F8');
    await b.check('the mail takes the place of the list', "!document.querySelector('.mails') && !!document.querySelector('.reader')");
    await b.shot('two-columns-mail');
    await b.click('.reader .back');
    await b.check('a button goes back to the list', "!document.querySelector('.reader') && document.activeElement.classList.contains('mails')");
    await b.key('Enter');
    await b.check('read again', "!document.querySelector('.mails') && !!document.querySelector('.reader')");
    await b.key('Escape');
    await b.check('then the list comes back', "!document.querySelector('.reader') && document.activeElement.classList.contains('mails')");
    await b.shot('two-columns-list');
    await b.key('F8');

    // The themes and the files
    await b.key('ctrl+,');
    await b.click('.tabs button:nth-child(3)');
    await b.click('.card:nth-child(3)');
    await b.check('a profile of shortcuts chosen', "wasAsked('set_settings', a => a.settings.keybindings === 'vi')");
    await b.shot('settings-profiles');
    await b.click('.file button');
    await b.check('their file opened', "wasAsked('edit_file', a => a.which === 'Keybindings') && document.querySelector('.tab.front').textContent.includes('keybindings.yaml') && !document.querySelector('.field')");
    await b.check('with the keyboard in its text', `document.activeElement.matches('.edit-layer') && ${TEXT}.startsWith('beside: true')`);
    await b.check('its keys and values in colour', "[...document.querySelectorAll('.hl-layer .y-key')].map(e => e.textContent).join('') === 'beside' && document.querySelector('.hl-layer .y-word')?.textContent === 'true'");
    await b.type('i[');
    await b.shot('file');
    await b.click('.compose .tool.end');
    await b.check('one that can not be read is kept open', "!!document.querySelector('dialog .danger') && !!document.querySelector('.compose')");
    await b.click('dialog button:not(.danger)');
    // The bracket closed itself
    await b.key('Backspace');
    await b.key('Delete');
    await b.type('a');
    await b.key('ctrl+s');
    await b.check('saved as text', "wasAsked('save_file', a => a.was === 'beside: true\\n' && a.text === 'abeside: true\\n')");
    await b.click('.tab.front .tool');
    await b.check('closed, back to the settings', "!document.querySelector('.compose') && !!document.querySelector('.settings')");
    await b.click('.tabs button:nth-child(5)');
    await b.click('.card:nth-child(4)');
    await b.check('a theme chosen', "wasAsked('set_settings', a => a.settings.theme === 'paper')");
    await b.key('Escape');
    for (const name of ['day', 'night', 'paper', 'fjord', 'dracula', 'contrast', 'metro']) {
        await b.js(`(async () => { ANSWERS.setup.theme = await (await fetch('/themes/${name}.css')).text(); ANSWERS.setup.settings.theme = '${name}'; ANSWERS.reloaded = true; window.dispatchEvent(new Event('focus')) })()`);
        await b.click('.line .what');
        await b.shot(`theme-${name}`);
    }
    await b.width(900);
    await b.shot('narrow');
    await b.width(1400);

    // Quit by its button
    await b.js('window.asked = []');
    await b.click('.tabbar > .tool');
    await b.check('the button quits', "wasAsked('quit')");

    await firstAccount(b);
}

/** The tab of the contacts, from the first connection. */
async function contacts(b) {
    const NAME = "document.querySelector('.card-shown h1')?.textContent";
    const fill = async (n, text, form = '.card-shown') => { await b.click(`${form} label:nth-of-type(${n}) input`); await b.key('ctrl+a'); await b.type(text); };
    await b.js('window.noContacts = true');
    const SERVER = '.contacts-server';
    await b.key('F9');
    await b.check('the login of the mails tried', "wasAsked('find_contacts') && !!document.querySelector('.toast.error')");
    await b.key('c');
    await b.check('the form of the server', "document.activeElement.matches('.contacts-server input') && document.querySelector('.contacts-server .help').textContent.includes('sync.infomaniak.com')");
    await fill(1, 'sync.infomaniak.com', SERVER);
    await fill(2, 'AB12345', SERVER);
    await fill(3, 'wrong', SERVER);
    await b.shot('contacts-server');
    await b.key('Enter');
    await b.check('a wrong password is told there', "!!document.querySelector('.toast.error') && !!document.querySelector('.contacts-server input')");
    await b.click(`${SERVER} .try button`);
    await b.check('the server of the contacts refuses', `document.querySelector('${SERVER} .try .bad')?.textContent.includes('CardDAV')`);
    await fill(3, 'secret', SERVER);
    await b.click(`${SERVER} .try button`);
    await b.check('the server of the contacts works', `!!document.querySelector('${SERVER} .try .good') && !document.querySelector('${SERVER} .try .bad')`);
    await b.click(`${SERVER} label:nth-of-type(3) input`);
    await b.key('Enter');
    await b.check('connected, in the account', "wasAsked('connect_contacts', a => a.server.account && a.server.login === 'AB12345') && document.querySelector('.contacts-server .danger') && document.querySelector('.contacts-server input').value.includes('sync.infomaniak.com') && !!document.querySelector('.toast.done')");
    await b.shot('accounts');
    await b.key('F9');
    await b.check('the contacts are there', `document.querySelectorAll('.cards-list li').length === 4 && ${NAME} === 'Anaïs Gautier'`);
    await b.check('the list has the keyboard', "document.activeElement.matches('.cards-list ul')");
    await b.shot('contacts');
    await b.key('ArrowDown');
    await b.check('the next contact', `${NAME} === 'Inès Marchal'`);
    await b.key('/');
    await b.type('velos jon');
    await b.check('looked for', `document.querySelectorAll('.cards-list li').length === 1 && ${NAME} === 'Jonas Petit'`);
    await b.key('Escape');
    await b.check('all of them again', "document.querySelectorAll('.cards-list li').length === 4");
    await b.key('n');
    await b.type('Zoé');
    await fill(4, 'zoe@example.org');
    await b.shot('contacts-form');
    await b.key('Enter');
    await b.check('a contact made', `${NAME} === 'Zoé' && wasAsked('save_contact', a => a.id === null && a.book === 'b1' && a.typed.emails === 'zoe@example.org')`);
    await b.key('e');
    await fill(2, 'Blanc');
    await b.key('Enter');
    await b.check('then changed', `${NAME} === 'Zoé Blanc' && document.querySelectorAll('.cards-list li').length === 5`);
    await b.key('Delete');
    await b.click('dialog .danger');
    await b.check('then deleted', "wasAsked('delete_contact') && document.querySelectorAll('.cards-list li').length === 4");
    await b.key('Home');
    await b.key('Enter');
    await b.shot('contacts-write');
    await b.check('a mail to a contact', "document.querySelector('.compose input')?.value === 'Anaïs Gautier <anais@example.org>'");
    const TO = "document.querySelector('.recipients input')";
    const names = "document.querySelectorAll('.recipients .names li').length";
    await b.js(`${TO}.focus(); ${TO}.setSelectionRange(99, 99)`);
    await b.type(', gau');
    await b.check('the other address of a contact is proposed', `${names} === 1`);
    await b.type('zzz');
    await b.check('nothing fits', `${names} === 0`);
    for (let i = 0; i < 6; i++) await b.key('Backspace');
    await b.type('s');
    await b.check('several fit', `${names} > 1`);
    await b.shot('names');
    await b.key('ArrowDown');
    await b.key('ArrowUp');
    await b.key('Enter');
    await b.check('one is taken, ready for another', `${TO}.value.startsWith('Anaïs Gautier <anais@example.org>, ') && ${TO}.value.endsWith('>, ') && ${names} === 0 && document.activeElement === ${TO}`);
    await b.type('jon');
    await b.key('Escape');
    await b.check('hidden by Escape, the mail stays', `${names} === 0 && ${TO}.value.endsWith(', jon')`);
    await b.key('ctrl+w');
    await b.key('F9');
    await b.key('Escape');
    // The settings, where the server was set
    await b.click('.tab:first-child [role=tab]');
    await b.click('.tab:nth-child(2) .tool');
    await b.check('the tab closed', "!document.querySelector('.contacts') && !!document.querySelector('.mails')");
}

/** Mails dragged to a folder, out of the spam, and folders in others. */
async function sorting(b) {
    const folder = (account, name) => `[data-account="${account}"][data-folder="${name}"]`;
    const asked = (action, count) => `wasAsked('act', a => JSON.stringify(a.action) === '${JSON.stringify(action)}' && a.ids.length === ${count})`;
    await b.js("window.asked = []; window.lines = document.querySelectorAll('.mails .line').length");
    await b.check('a folder under the one it is in', `document.querySelector('${folder('Atelier', 'Catalogue/Images')} span').textContent === 'Images'`);
    await b.js("document.querySelectorAll('.line').forEach((l, i) => l.dataset.who = l.querySelector('b').textContent)");
    await b.drag('[data-who="Studio Kerven"]', folder('Atelier', 'Factures'), true);
    await b.check('the folder under the mouse is shown', `document.querySelector('.entry.under')?.dataset.folder === 'Factures' && document.querySelector('.held').textContent.includes('Maquette') && document.querySelector('${folder('Perso', 'Archives')}').classList.contains('refused')`);
    await b.check('nothing is selected meanwhile', "!document.querySelector('.reader').dispatchEvent(new Event('selectstart', { bubbles: true, cancelable: true })) && getSelection().isCollapsed");
    await b.shot('drag');
    await b.key('Escape');
    await b.check('let go by Escape', "!document.querySelector('.held') && !wasAsked('act')");
    await b.drag('[data-who="Studio Kerven"]', '[data-who="Studio Kerven"] .date');
    await b.drag('[data-who="Studio Kerven"]', folder('Atelier', 'Factures'));
    await b.check('dropped on a folder', `${asked({ Move: 'Factures' }, 1)} && !wasAsked('read') && document.querySelectorAll('.mails .line').length === window.lines - 1`);
    await b.key('ctrl+z');
    await b.click(folder('Perso', 'Indésirables'));
    await b.click('.line .what');
    await b.check('a spam says so', "!!document.querySelector('.reader .notice')");
    await b.shot('spam');
    await b.click('.notice button');
    await b.check('not a spam', `${asked('NotSpam', 1)} && document.querySelectorAll('.mails .line').length === 0`);
    await b.key('ctrl+z');
    await b.shot('all-spam');
    await b.click('.pills button');
    await b.check('every spam deleted, for ten seconds to undo', `${asked('Delete', 1)} && document.querySelectorAll('.mails .line').length === 0 && !document.querySelector('.pills') && document.querySelector('.toast p').style.animationDelay === '10s'`);
    await b.click('.toast button');
    await b.check('then back', "document.querySelectorAll('.mails .line').length === 1 && !!document.querySelector('.pills button')");
    await b.right(folder('Perso', 'Indésirables'));
    await b.check('from the menu of the folder too', "document.querySelectorAll('.menu button').length === 2");
    await b.key('Escape');

    await b.drag(folder('Atelier', 'Factures'), folder('Atelier', 'Catalogue'), true);
    await b.check('a tag held over another', `document.querySelector('.entry.under')?.dataset.folder === 'Catalogue' && document.querySelector('.held').textContent === 'Factures' && document.querySelector('${folder('Perso', 'Archives')}').classList.contains('refused')`);
    await b.shot('drag-tag');
    await b.key('Escape');
    await b.drag(folder('Atelier', 'Factures'), folder('Atelier', 'Catalogue'));
    await b.check('a tag put in another', `wasAsked('move_folder', a => a.name === 'Factures' && a.into === 'Catalogue') && !!document.querySelector('${folder('Atelier', 'Catalogue/Factures')}')`);
    await b.right(folder('Atelier', 'Catalogue/Factures'));
    await b.click('.menu button:nth-child(4)');
    await b.check('the colours of a tag', "document.querySelectorAll('.menu button').length === 8 && document.querySelectorAll('.menu .dot').length === 7");
    await b.shot('tag-colours');
    await b.click('.menu button:nth-child(3)');
    await b.check('a tag in its colour', `!!document.querySelector('${folder('Atelier', 'Catalogue/Factures')} .tag')?.getAttribute('style').includes('--orange') && ANSWERS.setup.settings.tag_colors['Catalogue/Factures'] === 'orange'`);
    await b.shot('tag-coloured');
    await b.drag(folder('Atelier', 'Catalogue/Factures'), folder('Atelier', ''));
    await b.check('then in none', `!!document.querySelector('${folder('Atelier', 'Factures')}')`);

    await b.click('.account:nth-of-type(2) h3 .tool');
    await b.type('Devis');
    await b.key('Enter');
    await b.check('a new folder may go in another', "document.querySelector('dialog h2')?.textContent.includes('Devis') && document.querySelectorAll('dialog li').length === 4");
    await b.key('ArrowDown');
    await b.check('the choice of no folder stands out', "(c => c('li.alone') !== c('li:not(.alone):not([aria-selected=true])'))(css => getComputedStyle(document.querySelector('dialog ' + css)).color)");
    await b.shot('folder-place');
    await b.key('Enter');
    await b.check('made there', "wasAsked('create_folder', a => a.account === 'Atelier' && a.name === 'Catalogue/Devis')");
    await menus(b, folder, asked);
    await b.js("document.querySelector('.entries > .entry').click()");
    await b.check('back to every inbox', "document.querySelectorAll('.mails .line').length === window.lines");
}

/** The bar over the text, the copies, the mark of Emacs. */
async function writing(b) {
    const TEXT = "document.querySelector('.edit-layer').value";
    const button = n => `.formatting button:nth-child(${n})`;
    await b.js("window.keys = structuredClone(ANSWERS.setup.keybindings); ANSWERS.setup.keybindings.base = 'emacs'; ANSWERS.setup.keybindings.tables.editor = { set_mark: ['ctrl+space'], forward_char: ['ctrl+f'], bold: ['ctrl+b'] }; ANSWERS.reloaded = true; window.dispatchEvent(new Event('focus'))");
    await b.sleep(200);
    await b.js("document.querySelector('.buttons .main').click()");
    await b.check('only the recipients at first', "document.querySelectorAll('.compose .field input').length === 2 && document.activeElement.matches('.recipients input')");
    await b.shot('compose');
    await b.click('.recipients button');
    await b.check('the copies on demand', "document.querySelectorAll('.compose .field input').length === 4 && document.activeElement.matches('.copies input')");
    await b.type('bob@example.org');
    await b.click('.edit-layer');
    await b.type('one two');
    await b.key('Home');
    await b.key('ctrl+space');
    for (let i = 0; i < 3; i++) await b.key('ctrl+f');
    await b.check('the mark selects', "document.querySelector('.hl-layer .region')?.textContent === 'one'");
    await b.click(button(1));
    await b.check('bold by its button', `${TEXT}.startsWith('**one** two') || ${TEXT}.startsWith('*one* two')`);
    await b.js("ANSWERS.image = true; document.querySelector('.edit-layer').dispatchEvent(new KeyboardEvent('keydown', { key: 'Unidentified', code: 'Space', ctrlKey: true, bubbles: true, cancelable: true }))");
    await b.key('End');
    await b.check('and when the key has no name', "document.querySelector('.hl-layer .region')?.textContent.length > 0");
    await b.key('End');
    await b.click(button(8));
    await b.check('an image in the text', `${TEXT}.includes('/tmp/pic.png') && document.querySelector('.attached').textContent.includes('pic.png')`);
    await b.shot('formatting');
    await b.click('.attached button');
    await b.check('then taken away', `!${TEXT}.includes('pic.png') && !document.querySelector('.attached li')`);
    await b.click('.line .what');
    await b.check('a mail opened puts it in the drafts', "!document.querySelector('.compose') && !!document.querySelector('.reader') && wasAsked('save_draft', a => a.draft.cc === 'bob@example.org')");
    await b.js("ANSWERS.image = false; ANSWERS.setup.keybindings = window.keys; ANSWERS.reloaded = true; window.dispatchEvent(new Event('focus'))");
    await b.sleep(200);
}

/** The menus of the right button. */
async function menus(b, folder, asked) {
    const line = n => b.click(`.menu button:nth-child(${n})`);
    await b.right(folder('Atelier', 'Factures'));
    await b.check('the menu of a tag', "document.querySelectorAll('.menu button').length === 5 && document.activeElement.matches('.menu button')");
    await b.shot('menu-folder');
    await line(3);
    await b.check('its name to change', "document.querySelector('dialog input')?.value === 'Factures' && document.activeElement.matches('dialog input')");
    await b.key('ctrl+a');
    await b.type('Achats');
    await b.key('Enter');
    await b.check('renamed', `!!document.querySelector('${folder('Atelier', 'Achats')}')`);
    await b.right(folder('Atelier', 'Achats'));
    await line(5);
    await b.click('dialog .danger');
    await b.check('deleted', `wasAsked('delete_folder', a => a.name === 'Achats') && !document.querySelector('${folder('Atelier', 'Achats')}')`);
    await b.right('.account:nth-of-type(2) h3 span');
    await b.check('the menu of an account', "document.querySelectorAll('.menu button').length === 1");
    await b.key('Escape');
    await b.js("document.querySelector('.entries > .entry').click()");
    await b.check('the list again', "document.querySelectorAll('.mails .line').length === window.lines");
    await b.right('.mails .line:nth-of-type(2)');
    await b.shot('menu-mail');
    await b.check('the menu of a mail', "document.querySelectorAll('.menu button').length === 6");
    for (let i = 0; i < 4; i++) await b.key('ArrowDown');
    await b.key('Enter');
    await b.check('a spam', asked('Spam', 1));
    await b.key('ctrl+z');
}
