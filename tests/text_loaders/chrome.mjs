// Runs three's own loaders in Chrome, for those that need a DOM.

import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import { createRequire } from 'node:module';
import { pathToFileURL } from 'node:url';

export const THREE_DIR = process.env.THREE_JS_DIR || path.join( os.homedir(), 'src/vendor/three.js' );

// `page.evaluate( run, input )` in a page that can import `three` and, by
// their path in the vendor tree, its addons. Chrome is the one three's own
// `npm ci` downloads, or CHROME.
export async function inChrome( run, input ) {

	const { default: puppeteer } = await import( pathToFileURL( createRequire( path.join( THREE_DIR, 'package.json' ) ).resolve( 'puppeteer' ) ).href );
	const server = http.createServer( ( request, response ) => {

		const { pathname } = new URL( request.url, 'http://localhost' );
		if ( pathname === '/' ) {

			response.setHeader( 'content-type', 'text/html' );
			response.end( '<script type="importmap">{"imports":{"three":"/build/three.module.js"}}</script>' );
			return;

		}

		response.setHeader( 'content-type', 'text/javascript' );
		fs.createReadStream( path.join( THREE_DIR, path.normalize( pathname ) ) ).on( 'error', () => response.writeHead( 404 ).end() ).pipe( response );

	} );
	await new Promise( ( resolve ) => server.listen( 0, '127.0.0.1', resolve ) );
	const browser = await puppeteer.launch( { headless: true, executablePath: process.env.CHROME, args: [ '--no-sandbox' ] } );

	try {

		const page = await browser.newPage();
		await page.goto( `http://127.0.0.1:${ server.address().port }/` );
		return await page.evaluate( run, input );

	} finally {

		await browser.close();
		server.close();

	}

}
