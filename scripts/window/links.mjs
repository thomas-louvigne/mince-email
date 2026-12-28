// The links of a mail read that show the address of another site, and a sender that may be a false one.

export async function links(b) {
    const link = n => `document.querySelector('.mail').shadowRoot.querySelectorAll('a')[${n}]`;
    await b.js("ANSWERS.read.forEach(r => { r.html = r.mail.html; r.mail.doubtful = true; r.mail.html = '<a href=\"https://evil.example/x\">https://www.bank.example</a> <a href=\"https://www.bank.example/x\">https://bank.example</a>'; })");
    await b.key('p');
    await b.sleep(200);
    await b.key('n');
    await b.check('a sender that may be a false one is told', "document.querySelector('.notice.warning')?.textContent.includes('could not verify')");
    await b.js(`window.asked.length = 0; ${link(0)}.dispatchEvent(new MouseEvent('mouseover', { bubbles: true, composed: true })); ${link(0)}.click()`);
    await b.check('where a link leads is seen under the mouse', `${link(0)}.title === 'https://evil.example/x'`);
    await b.check('one that pretends is not opened', "document.querySelector('.feigned')?.textContent.includes('evil.example') && !wasAsked('open_link')");
    await b.shot('link-feigned');
    await b.click('.feigned button');
    await b.check('unless the user wants it', "wasAsked('open_link', a => a.url === 'https://evil.example/x') && !document.querySelector('.feigned')");
    await b.js(`${link(1)}.click()`);
    await b.check('an honest one is opened at once', "wasAsked('open_link', a => a.url === 'https://www.bank.example/x') && !document.querySelector('.feigned')");
    await b.js("ANSWERS.read.forEach(r => { r.mail.html = r.html; r.mail.doubtful = false; delete r.html; })");
    await b.key('p');
    await b.sleep(200);
    await b.key('n');
    await b.sleep(200);
}
