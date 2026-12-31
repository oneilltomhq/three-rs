// Regenerates `svg.json` from three.js' own SVGLoader, for
// `tests/loaders_svg.rs`.
//
//     node tests/text_loaders/gen_svg.mjs   # THREE_JS_DIR, CHROME
//
// Every SVG of the vendor tree is named, not copied; synthetic ones are in the
// oracle. Points and strokes are recorded as a count and an FNV-1a-64 of their
// Float32Array; the style without the values that are the default; the stroke
// width as the bits of its f64, since a stroke's joins depend on all of them.

import fs from 'node:fs';
import path from 'node:path';
import { inChrome, THREE_DIR } from './chrome.mjs';

const SVG_DIR = path.join( THREE_DIR, 'examples/models/svg' );
const names = fs.readdirSync( SVG_DIR, { recursive: true } ).filter( ( name ) => name.endsWith( '.svg' ) ).sort();
const files = Object.fromEntries( names.map( ( name ) => [ name, { text: fs.readFileSync( path.join( SVG_DIR, name ), 'utf8' ) } ] ) );

const svg = ( body, attributes = '' ) => `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink"${ attributes }>${ body }</svg>`;
const paths = ( ...ds ) => svg( ds.map( ( d ) => `<path stroke="red" d="${ d }"/>` ).join( '' ) );
const lengths = svg( '<rect x="1" y="1mm" width="1cm" height="1in"/><circle cx="1pt" cy="1pc" r="7px"/><ellipse cx="1" rx="2 " ry="3em"/><g stroke-width="2mm"><line x1="1cm" y2="2pt" stroke="blue"/></g>' );
const shapes = '<rect width="10" height="20"/><circle cx="5" cy="5" r="4"/><path d="M0 0 10 5A8 4 30 0 1 20 20Z"/><ellipse rx="3" ry="6"/>';

const synthetic = {
	absolute: { text: paths( 'M1 2L3 4 5 6H7 8V9 10C1 2 3 4 5 6 7 8 9 10 11 12S1 2 3 4 5 6 7 8Q1 2 3 4 5 6 7 8T9 10 1 2', 'M1,1 2,2 3,3Z', 'M 0 0 T 3 4 5 5 S 1 2 3 4' ) },
	relative: { text: paths( 'm1 2l3 4 5 6h7 8v9 10c1 2 3 4 5 6 7 8 9 10 11 12s1 2 3 4 5 6 7 8q1 2 3 4 5 6 7 8t9 10 1 2', 'm1,1 2,2 3,3z', 'm 1 1 t 3 4 5 5 s 1 2 3 4' ) },
	arcs: { text: paths( 'M10 10A5 5 0 0 1 20 20', 'M10 10a5 8 30 1 0 10 3 5 5 0 0110,10', 'M10 10a5 8 30 1130 3', 'M0 0A0 5 0 0 1 9 9A5 5 0 0 1 9 9a5 5 0 0 1 0 0L1 2', 'M0 0A1-2 20 0 1 9 9A3 3 0 1 1 12 9' ) },
	closing: { text: paths( 'M1 1L5 1 5 5ZL9 9ZM2 2zl3 3', 'M1 1ZL2 2', 'M1 1h4v4zm1 1h1v1z', 'm1 2 3', 'M1 1 2 2x3 3L4 4' ) },
	numbers: { text: paths( 'M1e1-2.5.5.5L1E+1 2e-1 .5.5-1+2', 'M1e2 3e-3L1e-7 12345678.9e-5 1.5e10 2e22 0e5 3 4e-9 5e-15', 'none', '' ) },
	transforms: { text: svg( [ 'translate(5)', 'translate(5, 6)', 'rotate(30)', 'rotate(30 5 6)', 'rotate(30 5)', 'scale(2)', 'scale(-2,3)', 'skewX(20)', 'skewY(-20)', 'matrix(1 2 3 4 5 6)', 'matrix(-1 .2 .3 1 5 6)', 'matrix(1 2 3)', 'translate(1) , rotate (10) scale( 2 )', 'scale(0 1)', 'scale(1 0)', 'bogus(1)', '' ].map( ( transform ) => `<g stroke="red" transform="translate(1 2)"><g transform="${ transform }">${ shapes }</g><path d="M0 0h1"/></g>` ).join( '' ) ) },
	rects: { text: svg( '<rect width="10" height="8" rx="2"/><rect width="10" height="8" ry="2"/><rect x="1" y="2" width="10" height="8" rx="20" ry="1"/><rect width="0" height="8"/><rect width="10" height="8" rx="0" ry="3"/><rect width="4"/>' ) },
	points: { text: svg( '<polygon points="0,0 10 0 10,-10"/><polyline points=" 1,2,3,4 5-6 7 8.e1 9 1e1 -.5+3 4 4 4"/><line/>' ) },
	lengths: { text: lengths },
	lengths_mm: { text: lengths, unit: 'mm' },
	lengths_in_at_72: { text: lengths, unit: 'in', dpi: 72 },
	styles: { text: svg( `<style>@import "x"; /* .a { fill: red } */ .a, #b{fill:#0F0;stroke-width:3} .c { fill: BLUE; stroke: rgb(1, 2, 3) }
		@media print { .a { fill: red } } path.a { fill: red } .a { opacity: .5; stroke-linejoin: round }</style><style type="text/x">.a{fill:red}</style>
		<path class="a" d="M0 0h1v1"/><path class=" c  a" d="M0 0h1v1"/><path id="b" class="c" d="M0 0h1v1"/><path class="a" style="fill:#123;stroke-width:-1;stroke-opacity:50%" fill="red" stroke="hsl(120,50%,50%)" d="M0 0h1v1"/>
		<g fill="none" stroke="currentColor" color="teal" stroke-linecap="square" stroke-miterlimit="9" fill-rule="evenodd" fill-opacity="2" stroke-opacity="-1" visibility="hidden"><path d="M0 0h9v9H0zM1 1h2v2H1z"/><path color="#abc" style="fill:currentColor;color:navy;fill-rule:nonzero" d="M0 0h9v9H0zM1 1h2v2H1z"/><path display="none" d="M0 0h1"/><g style="display:none"><path d="M0 0h1"/></g></g>
		<path opacity="0" stroke="none" fill="" d="M0 0h1v1"/><path opacity="50%" stroke-width="2em" stroke-linejoin="bevel" fill="rgb(10%,20%,30%)" d="M0 0h1v1"/>` ) },
	uses: { text: svg( '<defs><path id="p" d="M0 0h1v1" stroke="red"/><symbol id="s"><rect width="1" height="2"/></symbol></defs><symbol><path d="M0 0h1"/></symbol><use href="#p" x="5" y="6mm" fill="blue"/><use xlink:href="#s" y="1" transform="scale(2)"/><use href="#none"/><use/><clipPath><path d="M0 0h1"/></clipPath><g transform="scale(3)"><use href="#p"/></g><svg><use href="#p"/><g id="q"><path d="M1 1h1"/></g><use href="#q"/></svg>' ) },
	documents: { text: `<?xml version="1.0"?><!DOCTYPE svg [<!ENTITY blue "#00f">]><x:svg xmlns:x="http://www.w3.org/2000/svg"><x:path d="M0 0h1"/><path xmlns="http://www.w3.org/2000/svg" fill="&blue;" d="M0 0h1&#x76;1"/></x:svg>` },
	gradients: { text: svg( `<defs>
		<linearGradient id="l"><stop offset="0" stop-color="red"/><stop offset=".5" stop-color="#0f0" stop-opacity=".5"/><stop offset="100%" style="stop-color:blue;stop-opacity:25%"/></linearGradient>
		<linearGradient id="user" href="#l" gradientUnits="userSpaceOnUse" x1="2" y1="3" x2="9mm" y2="50%" spreadMethod="reflect" gradientTransform="rotate(30)"/>
		<linearGradient id="hard"><stop offset=".9" stop-color="white"/><stop offset=".25" stop-color="navy"/><stop offset=".25" stop-color="gold"/><stop/></linearGradient>
		<linearGradient id="flat" xlink:href="#l" x2="0"/><linearGradient id="none"/><linearGradient id="loop" href="#pool" x1=".5"/><linearGradient id="pool" href="#loop" y1=".5"><stop stop-color="tan"/></linearGradient>
		<radialGradient id="r" href="#l"/><radialGradient id="focus" href="#l" cx=".4" cy=".6" r=".3" fx=".3" fy=".5" spreadMethod="repeat"/><radialGradient id="outside" href="#hard" fx="1.2"/>
		<radialGradient id="moved" href="#user" cx="5" cy="5" r="4"/><radialGradient id="empty" href="#l" r="0"/></defs>
		<g transform="translate(5 5) rotate(20) scale(2 1)">${ [ 'l', 'user', 'hard', 'flat', 'none', 'loop', 'r', 'focus', 'outside', 'moved', 'empty', 'missing' ].map( ( id ) => `<ellipse cx="4" rx="6" ry="3" fill="url(#${ id })"/>` ).join( '' ) }</g><path fill="url( '#l' )" d="M0 0h1"/><path style="fill:url(#r) red" fill-opacity=".5" opacity=".5" d="M0 0h1v1"/>` ) },
};

const zigzag = [ 0, 0, 10, 0, 10, 10, 11, 10, 11, 9, 20, 20, 0, 19.9, 0.5, 19, 0.5, 19, 0.5, 15, 0.5, 12, - 4, 12 ];
const lines = {
	zigzag,
	mirrored: zigzag.map( ( v, i ) => i % 2 ? - v : v ),
	square: [ 0, 0, 10, 0, 10, 10, 0, 10, 0, 0 ],
	clockwise: [ 0, 0, 0, 10, 10, 10, 10, 0, 0, 0 ],
	closed: [ 0, 0, 10, 1, 4, 3, 9, 9, 2, 12, - 1, 1, 0, 0 ],
	closed_reversed: [ 0, 0, - 1, 1, 2, 12, 9, 9, 4, 3, 10, 1, 0, 0 ],
	segment: [ 1, 1, 4, 5 ],
	dot: [ 1, 1 ],
	short: [ 1, 1, 1.0001, 1 ],
	nothing: [],
};

const oracle = await inChrome( async ( { files, synthetic, lines } ) => {

	const THREE = await import( 'three' );
	const { SVGLoader } = await import( '/examples/jsm/loaders/SVGLoader.js' );
	const [ P, M ] = [ 0x100000001b3n, ( 1n << 64n ) - 1n ];

	const hash = ( values ) => {

		let h = 0xcbf29ce484222325n;
		const words = new Uint32Array( new Float32Array( values ).buffer );
		values.forEach( ( value, i ) => Number.isNaN( value ) && ( words[ i ] = 0x7fc00000 ) );
		for ( const byte of new Uint8Array( words.buffer ) ) h = ( ( h ^ BigInt( byte ) ) * P ) & M;
		return h.toString( 16 ).padStart( 16, '0' );

	};

	const digest = ( values ) => `${ values.length } ${ hash( values ) }`;
	const defaults = { color: '#000', fill: '#000', fillOpacity: 1, strokeOpacity: 1, strokeLineJoin: 'miter', strokeLineCap: 'butt', strokeMiterLimit: 4 };
	const flat = ( points ) => points.flatMap( ( { x, y } ) => [ x, y ] );
	const stroke = ( points, style, arcDivisions ) => {

		const geometry = SVGLoader.pointsToStroke( points, style, arcDivisions );
		return geometry && digest( [ ...geometry.attributes.position.array, ...geometry.attributes.uv.array ] );

	};

	const fill = ( path ) => {

		const material = SVGLoader.createFillMaterial( path );
		if ( ! material ) return null;
		const { map, opacity } = material;
		const result = { opacity };
		if ( map ) {

			const { width, height } = map.image;
			const { data } = map.image.getContext( '2d' ).getImageData( 0, 0, width, height );
			const pixels = [];
			for ( let i = 0; i < width * height; i += height === 1 ? 5 : 1009 ) pixels.push( ...data.subarray( i * 4, i * 4 + 4 ) );
			result.map = { size: [ width, height ], pixels, wrap: map.wrapS, mipmaps: map.generateMipmaps, matrix: map.matrix.elements };

		}

		return result;

	};

	const describe = ( { text, unit, dpi } ) => {

		const loader = new SVGLoader();
		if ( unit ) loader.defaultUnit = unit;
		if ( dpi ) loader.defaultDPI = dpi;
		return loader.parse( text ).paths.map( ( path ) => {

			const { style, transform } = path.userData;
			const { strokeWidth } = style;
			const strokeMaterial = SVGLoader.createStrokeMaterial( path );
			return {
				style: Object.fromEntries( Object.entries( style ).filter( ( [ name, value ] ) => name !== 'strokeWidth' && value !== defaults[ name ] ) ),
				strokeWidth: new BigUint64Array( new Float64Array( [ strokeWidth ] ).buffer )[ 0 ].toString( 16 ),
				color: path.color.toArray(),
				transform: transform.equals( new THREE.Matrix3() ) ? undefined : transform.elements,
				fill: fill( path ),
				stroke: strokeMaterial && { color: strokeMaterial.color.toArray(), opacity: strokeMaterial.opacity },
				subPaths: path.subPaths.map( ( subPath ) => {

					const points = subPath.getPoints();
					return [ subPath.autoClose, digest( flat( points ) ), stroke( points, style ) ];

				} ),
				shapes: path.toShapes().map( ( { curves, holes } ) => [ curves.length, holes.length ] ),
			};

		} );

	};

	const all = ( inputs, run ) => Object.fromEntries( Object.entries( inputs ).map( ( [ name, input ] ) => [ name, run( input ) ] ) );
	const strokes = {};
	for ( const [ name, values ] of Object.entries( lines ) ) {

		const points = [];
		for ( let i = 0; i < values.length; i += 2 ) points.push( new THREE.Vector2( values[ i ], values[ i + 1 ] ) );
		const of = {};
		for ( const join of [ 'miter', 'miter-clip', 'round', 'bevel' ] ) for ( const cap of [ 'butt', 'round', 'square' ] ) for ( const [ width, limit ] of [ [ 1, 4 ], [ 3, 1.2 ], [ 12, 10 ] ] ) {

			of[ `${ join } ${ cap } ${ width } ${ limit }` ] = stroke( points, SVGLoader.getStrokeStyle( width, '#000', join, cap, limit ), 5 );

		}

		strokes[ name ] = { points: values, strokes: of };

	}

	return { files: all( files, describe ), synthetic: all( synthetic, describe ), strokes };

}, { files, synthetic, lines } );

for ( const [ name, { text, unit, dpi } ] of Object.entries( synthetic ) ) oracle.synthetic[ name ] = { text, unit, dpi, paths: oracle.synthetic[ name ] };

// One line to a path.
const json = JSON.stringify( oracle, ( key, value ) => typeof value === 'number' ? Number( value.toPrecision( 12 ) ) : value ).replaceAll( '{"style"', '\n{"style"' ).replace( /"[^"]*":\{"points"/g, '\n$&' );
fs.writeFileSync( new URL( './svg.json', import.meta.url ), json + '\n' );
