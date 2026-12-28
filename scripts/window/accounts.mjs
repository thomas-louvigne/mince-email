// The first account: its form, its servers tried, then kept.
export async function firstAccount(b) {
    // Without an account
    await b.js("ANSWERS.setup.accounts = []; ANSWERS.folders = []; ANSWERS.mails = []; ANSWERS.reloaded = true; window.dispatchEvent(new Event('focus'))");
    await b.key('Escape');
    await b.check('the first account is asked for', "!!document.querySelector('.welcome .main')");
    await b.check('what needs an account is greyed', "document.querySelectorAll('.frame_actions button:disabled').length === 2");
    await b.shot('welcome');
    await b.click('.welcome .main');
    await b.check('its form opens', "!!document.querySelector('.settings input[type=email]')");
    await b.type('me@unknown.org');
    await b.key('Tab');
    await b.check('servers guessed are told under the test', "!!document.querySelector('.try + [role=status] .found-servers.error') && document.querySelectorAll('.found-servers').length === 1");
    await b.shot('guessed-servers');
    await b.type('secret');
    await b.key('Tab');
    await b.key('Tab');
    await b.check('servers that work are no longer told as guessed', "document.querySelectorAll('.try .good').length === 2 && !document.querySelector('.found-servers')");
    await b.click('.settings form .toolbar button:not(.main)');
    await b.click('.settings button.main');
    await b.click('.settings input[type=email]');
    await b.type('me@found.org');
    await b.key('Tab');
    await b.check('the servers are found', "document.querySelector('.found-servers')?.textContent.includes('imap.found.org:993') && !document.querySelector('details').open");
    await b.shot('new-account');
    await b.type('wrong');
    await b.key('Enter');
    await b.check('a wrong password is told', "!!document.querySelector('.toast.error') && !!document.querySelector('.settings form')");
    await b.check('and leaves by itself', "(s => s.animationName === 'leave' && s.animationDelay === '10s')(getComputedStyle(document.querySelector('.toast.error p')))");
    await b.click('.settings .password button');
    await b.check('the password is seen', "document.querySelector('.settings .password input').type === 'text' && document.querySelector('.settings .password input').value === 'wrong'");
    await b.click('.settings .password button');
    await b.click('.try button');
    await b.check('each server refuses', "[...document.querySelectorAll('.try .bad strong')].map(e => e.textContent).join() === 'IMAP,SMTP'");
    await b.js("document.querySelector('input[type=password]').select()");
    await b.type('secret');
    await b.check('what they said is gone with it', "!document.querySelector('.try [role=status] p')");
    // Its eye, then what follows
    await b.key('Tab');
    await b.key('Tab');
    await b.check('leaving the password tries the servers by itself', "document.querySelectorAll('.try .good').length === 2 && !wasAsked('save_account', a => a.password === 'secret')");
    await b.js("document.querySelector('input[type=password]').focus()");
    await b.key('Enter');
    await b.check('an account ready is told with joy', "document.querySelector('.ready')?.textContent.includes('me@found.org') && !!document.querySelector('.confetti i') && !document.querySelector('.settings form')");
    await b.shot('account-added');
    await b.js("document.querySelector('.settings .option button').click()");
    await b.check('its form opens again', "!!document.querySelector('.settings form')");
    await b.js("document.querySelector('.settings form button[type=submit]').click()");
    await b.check('a change is only said kept', "document.querySelector('.status.done')?.textContent.includes('Changes saved for me@found.org') && !document.querySelector('.ready, .confetti, .settings form')");
    await b.shot('account-changed');
}
