// The signatures: their tab of the settings, the one of the mail written, and the
// way from a recipient to the text by Tab.
export async function signatures(b) {
    const TEXT = "document.querySelector('.edit-layer').value";
    const add = async (name, text) => {
        await b.click('.settings .panel > .main');
        await b.type(name);
        await b.click('.settings textarea');
        await b.type(text);
        await b.click('.settings form .main');
        await b.check(`the signature ${name} is made`, `!document.querySelector('.settings form') && [...document.querySelectorAll('.settings .option strong')].some(s => s.textContent === '${name}')`);
    };
    await b.key('ctrl+,');
    await b.click('.tabs button:nth-child(6)');
    await add('Me', 'Ann of Lyon');
    await add('Work', 'ACME');
    await b.check('the first one is by default', "[...document.querySelectorAll('.settings .option button[aria-pressed]')].map(e => e.ariaPressed ?? e.getAttribute('aria-pressed')).join() === 'true,false'");
    await b.click('.settings .option:last-of-type button[aria-pressed]');
    await b.check('another one by default', "wasAsked('set_settings', a => a.settings.signature === 'Work.txt')");
    await b.click('.tab:first-child [role=tab]');
    await b.click('.tab:nth-child(2) .tool');

    await b.click('.buttons .main');
    await b.type('jon');
    await b.key('Tab');
    await b.check('Tab takes the contact and goes to the subject', "document.querySelector('.recipients input').value === 'Jonas Petit <jonas@velos.example>, ' && document.activeElement === [...document.querySelectorAll('.compose .field input')].at(-1)");
    await b.key('Tab');
    await b.check('then to the text', "document.activeElement.matches('.edit-layer')");
    const choose = file => b.js(`(s => { s.value = '${file}'; s.dispatchEvent(new Event('change', { bubbles: true })); })(document.querySelector('select.signature'))`);
    await choose('Me.txt');
    await b.check('a signature chosen', `${TEXT}.endsWith('-- \\nAnn of Lyon\\n') && document.activeElement.matches('.edit-layer')`);
    await choose('Work.txt');
    await b.check('then another one in its place', `${TEXT}.includes('ACME') && !${TEXT}.includes('Lyon') && document.querySelector('select.signature').value === 'Work.txt'`);
    await choose('');
    await b.check('then none', `!${TEXT}.includes('ACME')`);
    await b.key('ctrl+w');
}
