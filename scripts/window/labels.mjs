// The contacts under their labels, in the tab of the contacts with none looked for.
export async function labels(b) {
    const LINES = "[...document.querySelectorAll('.cards-list li')].map(l => l.textContent).join('|')";
    await b.key('l');
    await b.check('the contacts under their labels', `${LINES} === 'Équipe2|Vélo1|No label2' && wasAsked('set_settings', a => a.settings.contacts_by_label)`);
    await b.key('Enter');
    await b.check('a label opened', "document.querySelectorAll('.cards-list li').length === 5 && !!document.querySelector('.cards-list .label.open[aria-selected=true]')");
    await b.key('ArrowDown');
    await b.check('its first contact', "document.querySelector('.card-shown h1')?.textContent === 'Anaïs Gautier' && document.querySelector('.card-shown dl').textContent.includes('Équipe, Vélo')");
    await b.shot('contacts-labels');
    await b.key('/');
    await b.type('velo');
    await b.check('looked for by a label', "document.querySelector('.card-shown h1')?.textContent === 'Anaïs Gautier' && document.querySelectorAll('.cards-list .label.open').length === 3");
    await b.key('Escape');
    await b.click('.cards-list .label');
    await b.check('the label folded by the mouse', "document.querySelectorAll('.cards-list li').length === 3");
    await b.click('.cards-list .tool[aria-pressed]');
    await b.check('one after the other again', "document.querySelectorAll('.cards-list li').length === 4 && !document.querySelector('.cards-list .label')");
    await b.key('Home');
}
