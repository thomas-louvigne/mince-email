// What the next key acts on while mails are sorted, and what the list tells.
const AT = "document.querySelector('.line.at')";
const WHO = `${AT}?.querySelector('b').textContent`;

/** Every inbox shown, the cursor at the top and nothing told. */
async function start(b) {
    await b.js("document.querySelector('.entries > .entry').click()");
    await b.sleep(200);
    await b.js('window.asked = []');
}

export async function triage(b) {
    await start(b);
    await b.check('the language is told to screen readers', "document.documentElement.lang === 'en'");
    await b.js("document.querySelector('.grip[role=separator]').focus(); window.wide = document.querySelector('.grip').getAttribute('aria-valuenow')");
    await b.key('ArrowRight');
    await b.check('a column made wider with the keyboard', "wasAsked('set_settings') && Number(document.querySelector('.grip').getAttribute('aria-valuenow')) === Number(window.wide) + 1");
    await b.key('ArrowLeft');
    await start(b);
    await b.check('a folder chosen gives the keyboard to the list', "document.activeElement.classList.contains('mails')");
    await b.key('ArrowDown');
    await b.key('ArrowDown');
    await b.js(`window.who = ${WHO}`);
    await b.key('Enter');
    await b.check('Enter then opens the mail of the cursor', `document.activeElement.classList.contains('reader') && ${WHO} === window.who`);
    await b.check('its line stays marked', `getComputedStyle(${AT}).boxShadow !== 'none' && ${AT}.getAttribute('aria-current') === 'true'`);

    // Two mails selected, another one read: the keys act on those selected
    await b.click('.line:nth-of-type(5) .pick');
    await b.click('.line:nth-of-type(6) .pick');
    await b.js("document.querySelectorAll('.line')[1].querySelector('.what').click()");
    await b.sleep(200);
    await b.key('s');
    await b.check('the selection seen is what the keys act on', "wasAsked('act', a => 'Star' in a.action && a.ids.length === 2) && document.querySelectorAll('.line.picked[aria-selected=true]').length === 2");
    await b.js("[...document.querySelectorAll('.reader .toolbar button')].find(e => e.getAttribute('aria-label') === ANSWERS.setup.texts?.action_archive || e.querySelector('path').getAttribute('d').startsWith('M4 5h16v4')).click()");
    await b.check('a button of the mail read is about that mail', "wasAsked('act', a => a.action === 'Archive' && a.ids.length === 1) && document.querySelectorAll('.line.picked').length === 2");
    await b.key('ctrl+z');
    await b.sleep(200);
    await b.click('.selection .tool:nth-of-type(2)');
    await b.check('the bar of the selection gives the keyboard back', "document.activeElement.classList.contains('mails') && !document.querySelector('.selection')");
    await b.key('ctrl+z');
    await b.sleep(200);

    await b.key('Home');
    await b.key('ArrowDown');
    await b.js(`window.who = ${WHO}`);
    await b.key('e');
    await b.check('the next mail has the cursor', `${WHO} !== window.who`);
    await b.key('ArrowDown');
    await b.check('what can be undone stays while the cursor moves', "!!document.querySelector('.toast button')");
    await b.key('ctrl+z');
    await b.check('undone, the cursor is back on it', `${WHO} === window.who`);

    // A search, left for the list it began in
    await b.key('/');
    await b.type('zzz');
    await b.key('Enter');
    await b.check('nothing found is said in view', "(e => e?.textContent.includes('zzz') && e.getBoundingClientRect().bottom < innerHeight)(document.querySelector('.mails > .empty'))");
    await b.shot('nothing-found');
    await b.key('Escape');
    await b.check('Escape goes back to the list and its cursor', `!document.querySelector('.empty') && ${WHO} === window.who`);

    // The mails can not be read, then can
    await b.js("window.unreadable = true; document.querySelectorAll('.entries > .entry')[1].click()");
    await b.check('a list that fails offers to try again', "!!document.querySelector('.mails .empty button')");
    await b.js('window.unreadable = false');
    await b.click('.mails .empty button');
    await b.check('and the mails come', "document.querySelectorAll('.mails .line').length > 0");

    await start(b);
    await b.js("tell({ Failed: ['Atelier', { key: 'error_login', detail: '' }] })");
    await b.key('ArrowDown');
    await b.check('an error stays while the cursor moves, and is an alert', "!!document.querySelector('.toast.error[role=alert] p')");
    await b.key('x');
    await b.key('Escape');
    await b.check('its account keeps the reason', "!document.querySelector('.toast.error p') && document.querySelectorAll('h3 .failed').length === 1 && document.querySelector('h3 .failed').title.length > 10");
    await b.js("tell({ Syncing: ['Atelier', true] }); tell({ Syncing: ['Atelier', false] })");
    await b.check('until it is synchronised again', "!document.querySelector('h3 .failed')");

    await long(b);
    await narrow(b);
}

/** Hundreds of mails, by pages. */
async function long(b) {
    await b.js("window.few = ANSWERS.mails; ANSWERS.mails = [...Array(300)].map((_, i) => ({ ...window.few[1], id: { ...window.few[1].id, uid: 1000 + i }, message_id: `long${i}`, references: [], date: window.few[1].date - i }))");
    await start(b);
    await b.key('PageDown');
    await b.check('a page of the list', `(n => n > 4 && n < 30)(Number(${AT}?.id.slice(5)))`);
    await b.key('Home');
    await b.js("document.querySelector('.mails').scrollTop = 9000");
    await b.check('the line of the cursor is drawn out of view too', "!!document.getElementById(document.querySelector('.mails').getAttribute('aria-activedescendant')) && document.querySelector('.line').getAttribute('aria-setsize') === '300'");
    await b.js('ANSWERS.mails = window.few');
    await start(b);
}

/** The narrowest window, then a large text. */
async function narrow(b) {
    await b.width(900);
    await b.check('the senders are read in a narrow window', "[...document.querySelectorAll('.line .who b')].every(e => e.clientWidth >= Math.min(e.scrollWidth, 40)) && [...document.querySelectorAll('.line .date')].every(e => e.scrollWidth <= e.clientWidth + 1)");
    await b.check('and no mark is cut', "[...document.querySelectorAll('.line .marks')].every(e => e.scrollWidth <= e.clientWidth + 1)");
    await b.click('.line:nth-of-type(4) .pick');
    await b.check('every button of the selection too', "[...document.querySelectorAll('.selection button')].every(e => e.getBoundingClientRect().right <= document.querySelector('.column.list').getBoundingClientRect().right)");
    await b.shot('narrow-selection');
    await b.key('Escape');
    await b.width(1400);
    const size = n => b.js(`ANSWERS.setup.settings.font_size = ${n}; ANSWERS.reloaded = true; window.dispatchEvent(new Event('focus'))`);
    await b.js("window.tall = document.querySelector('.line').offsetHeight");
    await size(22);
    await b.check('the list follows the size of the text', "document.querySelector('.line').offsetHeight > window.tall * 1.4 && parseFloat(getComputedStyle(document.querySelector('.line b')).fontSize) > 20");
    await size(15);
    await b.sleep(200);
}
