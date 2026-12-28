import { expandUrls } from '../ui/src/batch.js';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

assert.deepEqual(expandUrls('https://a.org/f[01-02].zip\nhttps://a.org/f02.zip'),['https://a.org/f01.zip','https://a.org/f02.zip']);
for (const v of ['file:///a','http://a.org/[2-1]', 'https://a.org/[1-501]']) assert.throws(()=>expandUrls(v));
const bg = readFileSync('extension/src/background.js','utf8');
for (const ok of [false,true]) {
  const calls=[];
  const ctx = {
    getSettings: async()=>({intercept:true}), matchesCaptureTypes:()=>true, ping:async()=>({}),
    sendToApp:async()=>{calls.push('send');return {ok}},
    api:{storage:{local:{get:async()=>({})}},downloads:{cancel:async()=>calls.push('cancel'),erase:async()=>calls.push('erase')}}
  };
  vm.runInNewContext(bg.slice(bg.indexOf('async function interceptDownload'), bg.indexOf('if (api.downloads?.onDeterminingFilename)')),ctx);
  assert.equal(await ctx.interceptDownload({url:'https://a.org/file.zip'}),ok);
  assert.deepEqual(calls,ok?['send','cancel','erase']:['send']);
}
