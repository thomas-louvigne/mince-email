// A CSV file put in the contacts, in the tab of the contacts.
export async function importing(b) {
    await b.key('i');
    await b.check('the file chosen is told', "document.querySelector('.import')?.textContent.includes('3 contacts in the file') && document.querySelector('.import').textContent.includes('google.csv') && document.querySelector('.import').textContent.includes('1 rows')");
    await b.check('its place proposed', "document.querySelector('.import select').value === 'b1' && document.querySelector('.import .danger').textContent === 'Replace the 4 there'");
    await b.shot('contacts-import');
    await b.key('Escape');
    await b.check('given up', "!document.querySelector('.import') && !wasAsked('import_contacts')");
    await b.click('.cards-list .tool:nth-of-type(3)');
    await b.click('.import .main');
    await b.check('imported beside the others', "wasAsked('import_contacts', a => a.path === '/tmp/google.csv' && a.book === 'b1' && !a.replace) && !document.querySelector('.import') && document.querySelector('.toast.done')?.textContent.includes('3 contacts imported')");
    await b.key('i');
    await b.click('.import .danger');
    await b.check('imported in their place', "wasAsked('import_contacts', a => a.replace) && document.querySelector('.toast.done')?.textContent.includes('/tmp/before.vcf')");
    await b.js("document.querySelector('.cards-list ul').focus()");
}
