'use strict';

const { LinkClient } = require('../app/link-client');

(async () => {
  const client = new LinkClient();
  const host = process.argv[2] || '192.168.31.223';
  const action = process.argv[3] || 'get';
  const value = Number(process.argv[4]);
  try {
    if (action === 'set') {
      const result = await client.setVolume(value, undefined, host);
      console.log('SET_RESULT', JSON.stringify(result));
    } else {
      const snap = await client.connect(host);
      console.log('CONNECTED', JSON.stringify(snap));
    }
    if (action === 'read') {
      const settings = await client.readSettings();
      console.log('SETTINGS', JSON.stringify(settings));
    }
  } catch (error) {
    console.error('FAILED', error && error.message);
  } finally {
    await client.disconnect();
  }
  process.exit(0);
})();
