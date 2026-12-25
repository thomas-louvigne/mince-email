// The headings bigger in the text written, with the cursor and the mouse where they are seen.
export async function headings(b) {
    const type = text => b.js(`(() => { const t = document.querySelector('.edit-layer'); t.focus(); t.value = ${JSON.stringify(text)}; t.dispatchEvent(new InputEvent('input', { bubbles: true })) })()`);
    const at = "[document.querySelector('.edit-layer').selectionStart, document.querySelector('.edit-layer').selectionEnd].join()";
    // The middle of the letters `a..b` of the line `n`
    const spot = (n, a, b) => `(() => { const w = document.createTreeWalker(document.querySelectorAll('.hl-layer > .ln')[${n}], 4); let left = ${a}, t; while ((t = w.nextNode()) && left >= t.length) left -= t.length; const r = document.createRange(); r.setStart(t, left); r.setEnd(t, left + ${b - a}); const x = r.getBoundingClientRect(); return [x.x, x.y + x.height / 2] })()`;
    await b.js("document.querySelector('.buttons .main').click()");
    await b.check('a mail to write', "!!document.querySelector('.edit-layer')");
    for (const m of ['#', '*']) {
        await type([`${m} One title`, `${m}${m} Two`, `${m}${m}${m} Three`, `${m}${m}${m}${m} Four`, 'some plain words'].join('\n'));
        if (await b.js("!!document.querySelector('.hl-layer .h1')")) break;
    }
    const size = c => `parseFloat(getComputedStyle(document.querySelector('.hl-layer .${c}')).fontSize)`;
    await b.check('the headings are bigger, down to the third', `${size('h1')} > ${size('h2')} && ${size('h2')} > ${size('h3')} && ${size('h3')} > ${size('h4')} && ${size('h4')} === parseFloat(getComputedStyle(document.querySelector('.hl-layer')).fontSize)`);
    await b.key('ctrl+Home');
    await b.key('End');
    await b.check('the cursor is as high as the heading', "document.querySelector('.caret.h1') && document.querySelector('.caret.h1').getBoundingClientRect().left > document.querySelector('.hl-layer .ln').getBoundingClientRect().left + 50");
    await b.shot('headings');
    const press = async (n, a, clicks = 1) => { const [x, y] = await b.js(spot(n, a, a + 1)); await b.mouse('mousePressed', x + 1, y, clicks); await b.mouse('mouseReleased', x + 1, y, clicks); };
    await press(0, 6);
    await b.check('a press goes to the letter seen in a heading', `${at} === '6,6'`);
    const last = await b.js("document.querySelector('.edit-layer').value.lastIndexOf('\\n') + 1");
    await press(4, 5);
    await b.check('and under them', `${at} === '${last + 5},${last + 5}'`);
    await press(4, 6, 2);
    await b.check('two presses take the word, in colour', `${at} === '${last + 5},${last + 10}' && document.querySelector('.hl-layer .region')?.textContent === 'plain'`);
    await press(4, 6, 3);
    await b.check('three the line', `${at} === '${last},${last + 16}'`);
    const [x, y] = await b.js(spot(4, 11, 12)), [toX, toY] = await b.js(spot(0, 2, 3));
    await b.mouse('mousePressed', x + 1, y);
    await b.mouse('mouseMoved', (x + toX) / 2, (y + toY) / 2);
    await b.mouse('mouseMoved', toX + 1, toY);
    await b.mouse('mouseReleased', toX + 1, toY);
    await b.check('the mouse drawn over the text selects it, backwards too', `${at} === '2,${last + 11}' && document.querySelector('.edit-layer').selectionDirection === 'backward'`);
    await b.shot('headings-selected');
    await type(Array.from({ length: 60 }, (_, i) => `${i % 2 ? 'text' : '# Title'} ${i}`).join('\n'));
    await b.key('ctrl+End');
    await b.check('a long text keeps its cursor in view', "(() => { const c = document.querySelector('.caret').getBoundingClientRect(), e = document.querySelector('.editor').getBoundingClientRect(); return c.top >= e.top && c.bottom <= e.bottom && document.querySelector('.edit-layer').value.endsWith('59') })()");
    await type('');
    await b.key('Escape');
}
