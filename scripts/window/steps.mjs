// What a user does in the window, by the keyboard and the mouse.
const TEXT = "document.querySelector('.edit-layer').value";

export default async function steps(b) {
    await b.check('the mails are listed', "document.querySelectorAll('.mails .line').length === 2");
    await b.shot('start');

    // Read
    await b.key('ArrowDown');
    await b.key('Enter');
    await b.check('a mail opens', "document.querySelector('.reader h1')?.textContent === 'All'");
    await b.check('it is marked read', "wasAsked('act', a => a.action.Seen)");
    await b.check('nothing of it runs', "(() => { const m = document.querySelector('.mail').shadowRoot; return m.textContent.includes('Hello') && !m.querySelector('script, iframe, [onclick]') })()");
    await b.check('its remote images are blocked', "!document.querySelector('.mail').shadowRoot.innerHTML.includes('tracker') && !!document.querySelector('.notice')");
    await b.shot('read');
    await b.click('.notice button');
    await b.check('they are asked for', "wasAsked('read', a => a.images)");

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
    await b.js('window.refuse = true');
    await b.key('ctrl+Enter');
    await b.check('a mail that can not leave comes back', "!!document.querySelector('.compose') && !!document.querySelector('.status.error')");
    await b.js('window.refuse = false');
    await b.key('ctrl+Enter');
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
    for (const [n, name] of ['accounts', 'options', 'shortcuts', 'frames', 'themes'].entries()) { await b.click(`.tabs button:nth-child(${n + 1})`); await b.shot(`settings-${name}`); }
    await b.click('.tabs button:nth-child(3)');
    await b.click('.key');
    await b.key('F7');
    await b.key('Enter');
    await b.check('a shortcut changed', "wasAsked('set_keybindings', a => a.keybindings.tables.app.compose[0] === 'F7')");
    await b.click('.key');
    await b.key('ctrl+k');
    await b.key('Enter');
    await b.check('one already taken is refused', "!!document.querySelector('.status.error')");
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
    await b.click('.line:first-of-type .count');
    await b.check('a conversation unfolds', "document.querySelectorAll('.line.inside').length === 2");
    await b.click('.line .what');
    await b.check('a mail opens with its conversation', "document.querySelectorAll('.stops .entry').length === 3");
    await b.shot('accounts');
    await b.click('.pills button:nth-child(3)');
    await b.check('one account alone', "document.querySelectorAll('.mails .line').length === 4 && document.querySelectorAll('.track').length === 1");
    await b.click('.pills button');

    // A mail in a tab of its own
    await b.js("[...document.querySelectorAll('.line')].slice(1, 3).forEach(l => l.dispatchEvent(new MouseEvent('click', { bubbles: true, ctrlKey: true })))");
    await b.check('Ctrl and a click open tabs behind', "document.querySelectorAll('.tab').length === 3 && !!document.querySelector('.mails')");
    await b.key('ctrl+Tab');
    await b.check('a tab shows its mail alone', "!document.querySelector('.mails') && document.querySelector('.reader h1').textContent === document.querySelector('.tab.front span').textContent");
    await b.key('ctrl+r');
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
    await b.check('their file opened', "wasAsked('edit_file', a => a.which === 'Keybindings')");
    await b.click('.tabs button:nth-child(5)');
    await b.click('.card:nth-child(4)');
    await b.check('a theme chosen', "wasAsked('set_settings', a => a.settings.theme === 'paper')");
    await b.key('Escape');
    for (const name of ['day', 'night', 'paper', 'fjord', 'contrast', 'metro']) {
        await b.js(`(async () => { ANSWERS.setup.theme = await (await fetch('/themes/${name}.css')).text(); ANSWERS.setup.settings.theme = '${name}'; ANSWERS.reloaded = true; window.dispatchEvent(new Event('focus')) })()`);
        await b.click('.line .what');
        await b.shot(`theme-${name}`);
    }
    await b.width(900);
    await b.shot('narrow');
    await b.width(1400);

    // Quit by its button
    await b.js('window.asked = []');
    await b.click('.frame_actions .end + .tool');
    await b.check('the button quits', "wasAsked('quit')");

    // Without an account
    await b.js("ANSWERS.setup.accounts = []; ANSWERS.folders = []; ANSWERS.mails = []; ANSWERS.reloaded = true; window.dispatchEvent(new Event('focus'))");
    await b.key('Escape');
    await b.check('the first account is asked for', "!!document.querySelector('.welcome .main')");
    await b.check('what needs an account is greyed', "document.querySelectorAll('.frame_actions button:disabled').length === 2");
    await b.shot('welcome');
    await b.click('.welcome .main');
    await b.check('its form opens', "!!document.querySelector('.settings input[type=email]')");
    await b.type('me@found.org');
    await b.key('Tab');
    await b.check('the servers are found', "document.querySelector('.found-servers')?.textContent.includes('imap.found.org:993') && !document.querySelector('details').open");
    await b.shot('new-account');
    await b.type('wrong');
    await b.key('Enter');
    await b.check('a wrong password is told', "!!document.querySelector('.toast.error') && !!document.querySelector('.settings form')");
    await b.js("document.querySelector('input[type=password]').select()");
    await b.type('secret');
    await b.key('Enter');
    await b.check('an account added is told', "document.querySelector('.toast.done')?.textContent.includes('me@found.org') && !document.querySelector('.settings form')");
    await b.shot('account-added');
}
