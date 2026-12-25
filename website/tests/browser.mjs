import assert from 'node:assert/strict';
import {chromium} from 'playwright';
import AxeBuilder from '@axe-core/playwright';
import {editions} from '../src/downloads.mjs';

const url = process.env.PREVIEW_URL || 'http://127.0.0.1:4322/NoteStackX/';
const browser = await chromium.launch({channel: process.platform==='win32' ? 'msedge' : undefined});
try {
  for(const [width,height] of [[1440,960],[1280,720],[1024,800],[768,1024],[550,890],[390,844],[320,680]]) {
    const context=await browser.newContext({viewport:{width,height},reducedMotion:'reduce'});
    const page=await context.newPage();
    page.setDefaultTimeout(5000);
    const errors=[];
    page.on('pageerror',e=>errors.push(e.message));
    page.on('response',r=>{if(!r.ok()) errors.push(r.url())});
    page.on('request',r=>{if(!r.url().startsWith(new URL(url).origin) && !/^(file|data):/.test(r.url())) errors.push(r.url())});
    await page.goto(url);
    await page.evaluate(()=>document.fonts.ready);
    const fit=async()=>assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth),width);
    await fit();
    await page.screenshot({path:'test-results/'+width+'.png',fullPage:true});
    const audit=async()=>{
      if(width!==1440 && width!==390)return;
      const result=await new AxeBuilder({page}).withTags(['wcag2a','wcag2aa','wcag21a','wcag21aa']).analyze();
      assert.deepEqual(result.violations.map(v=>[v.id,v.nodes.map(n=>[n.target,n.failureSummary])]),[]);
    };
    await audit();
    await page.locator('.theme').click();
    assert.equal(await page.locator('.theme').getAttribute('aria-pressed'),'true');
    if(width===1440)await page.screenshot({path:'test-results/dark.png'});
    await audit();
    await page.locator('.theme').click();
    if(width<=760){
      await page.locator('.menu').click();
      await page.keyboard.press('Escape');
      assert.equal(await page.locator('nav').isVisible(),false);
      await page.locator('.menu').click();
    }
    await page.locator('nav a').first().click();
    assert.ok(page.url().endsWith('#features'));
    await page.locator('.portable summary').click();
    assert.equal(await page.locator('.portable a:visible').count(),2);
    await page.keyboard.press('Escape');
    assert.equal(await page.locator('.portable a:visible').count(),0);
    for(const file of editions) assert.equal(await page.locator('a[href="'+file.url+'"]').count(),2);
    const tabs=page.getByRole('tab');
    await tabs.first().focus();
    for(let i=0;i<3;i++){
      if(i) await page.keyboard.press('ArrowRight');
      assert.equal(await tabs.nth(i).getAttribute('aria-selected'),'true');
      assert.equal(await page.getByRole('tabpanel').count(),1);
      await page.locator('.capture:visible').evaluate(image=>image.decode());
      await fit();
    }
    await page.locator('.zoom:visible').click();
    await page.getByRole('dialog').waitFor();
    await page.keyboard.press('Escape');
    await page.getByRole('dialog').waitFor({state:'hidden'});
    const search=page.getByRole('searchbox');
    await search.fill('ctrl + shift + m');
    assert.equal(await page.locator('.commands li:visible').count(),1);
    await search.fill('not-in-the-list');
    await page.getByRole('status').waitFor();
    await search.clear();
    assert.equal(await page.locator('.commands li:visible').count(),16);
    await page.locator('.faq summary').first().click();
    await page.locator('.faq details[open] p').waitFor();
    await fit();
    assert.deepEqual(errors,[]);
    console.log(width,'passed');
    await context.close();
  }
} finally {
  await browser.close();
}
