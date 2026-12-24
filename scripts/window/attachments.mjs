// The attachments of a mail read: looked at, saved in a chosen folder, shown there.

export async function attachments(b) {
    const one = n => `.attachment:nth-child(${n})`;
    await b.js("ANSWERS.read.forEach(r => { r.was = r.mail.attachments; r.mail.attachments = ['bill.pdf', 'torn.png', 'notes.txt'].map((name, index) => ({ index, name, mime: 'application/octet-stream', size: 4200 })); })");
    await b.key('p');
    await b.sleep(200);
    await b.key('n');
    await b.sleep(300);
    await b.check('a PDF is drawn under its name', `(() => { const i = document.querySelector('${one(1)} img'); return i?.naturalHeight === 1200 && i.clientHeight > 50 && i.alt === 'bill.pdf' })()`);
    await b.check('a broken image says it has no preview', `!!document.querySelector('${one(2)} small') && !document.querySelector('${one(2)} img')`);
    await b.check('a text has none', `!document.querySelector('${one(3)} :is(img, small)')`);
    await b.js('window.giveUp = true');
    await b.click(`${one(1)} .entry`);
    await b.check('without a folder, nothing is saved', "wasAsked('choose_folder') && !wasAsked('save_attachments') && !document.querySelector('.in-folder')");
    await b.js('window.giveUp = false');
    await b.click(`${one(1)} .entry`);
    await b.check('saved in the folder chosen', "wasAsked('save_attachments', a => a.index === 0 && a.dir === '/tmp/Chosen') && document.querySelectorAll('.in-folder').length === 1");
    await b.shot('attachments');
    await b.click(`${one(1)} .in-folder`);
    await b.check('then shown there', "wasAsked('show_in_folder', a => a.path === '/tmp/Chosen/0.pdf')");
    // Left before its pictures come
    await b.js("window.lateNow = true");
    for (const k of ['p', 'n', 'p', 'n']) await b.key(k);
    await b.sleep(500);
    await b.js('window.lateNow = false');
    await b.check('left while it is drawn, the window goes on', `document.querySelector('${one(1)} img')?.naturalHeight === 1200`);
    await b.js("ANSWERS.read.forEach(r => { r.mail.attachments = r.was; delete r.was; })");
}
