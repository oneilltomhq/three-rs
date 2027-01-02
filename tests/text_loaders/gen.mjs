// Regenerates `oracle.json` from three.js' own MTLLoader, STLLoader, XYZLoader
// and GCodeLoader, so `tests/loaders_text.rs` grades the Rust loaders against
// the JavaScript ones rather than against themselves.
//
//     node tests/text_loaders/gen.mjs   # THREE_JS_DIR, or ~/src/vendor/three.js
//
// `parse()` is pure work on a string or a buffer, so it runs under node, each
// loader copied to a temp file as `tests/obj/gen.mjs` does. MTLLoader's
// textures come from a LoadingManager handler that notes the URL and makes an
// empty texture.
//
// Files of the vendor tree are named, not copied. Synthetic inputs are in the
// oracle, as text or as hex. Attributes are recorded as in
// `tests/obj/oracle.json`: a count, a hash of the Float32Array and its first
// values as bit patterns.

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const THREE_DIR = process.env.THREE_JS_DIR || path.join( os.homedir(), 'src/vendor/three.js' );
const build = pathToFileURL( path.join( THREE_DIR, 'build/three.module.js' ) ).href;
const THREE = await import( build );

const tmp = fs.mkdtempSync( path.join( os.tmpdir(), 'text-loaders-oracle-' ) );

async function load( name ) {

	const patched = path.join( tmp, `${ name }.mjs` );
	fs.writeFileSync( patched, fs.readFileSync( path.join( THREE_DIR, `examples/jsm/loaders/${ name }.js` ), 'utf8' )
		.replace( "from 'three'", `from '${ build }'` ) );
	return ( await import( pathToFileURL( patched ).href ) )[ name ];

}

const MTLLoader = await load( 'MTLLoader' );
const STLLoader = await load( 'STLLoader' );
const XYZLoader = await load( 'XYZLoader' );
const GCodeLoader = await load( 'GCodeLoader' );

// STLLoader reports a face without one normal and three vertices.
console.error = () => {};

// FNV-1a 64 over bytes.
function fnv1a64( bytes ) {

	let h = 0xcbf29ce484222325n;
	const p = 0x100000001b3n;
	const m = ( 1n << 64n ) - 1n;
	for ( let i = 0; i < bytes.length; i ++ ) h = ( ( h ^ BigInt( bytes[ i ] ) ) * p ) & m;
	return h.toString( 16 ).padStart( 16, '0' );

}

function describeGeometry( geometry ) {

	const attributes = {};
	for ( const [ name, attribute ] of Object.entries( geometry.attributes ) ) {

		const { buffer, byteOffset, byteLength, length } = attribute.array;
		attributes[ name ] = {
			count: attribute.count,
			hash: fnv1a64( new Uint8Array( buffer, byteOffset, byteLength ) ),
			head: Array.from( new Uint32Array( buffer, byteOffset, Math.min( length, 12 ) ) ),
		};

	}

	return { attributes, groups: geometry.groups.map( ( g ) => [ g.start, g.count, g.materialIndex ] ) };

}

const read = ( file ) => fs.readFileSync( path.join( THREE_DIR, 'examples/models', file ) );
const arrayBuffer = ( bytes ) => new Uint8Array( bytes ).buffer;
// `FileLoader`'s `response.text()`.
const decode = ( bytes ) => new TextDecoder().decode( bytes );

// XYZ

const xyz = ( text ) => describeGeometry( new XYZLoader().parse( text ) );

const xyzCases = {
	colors: '# comment\n0 0 0 255 128 0\r\n  1 2\t3   10 20 30  \n',
	skipped: '1 2\n1 2 3 4\n\n1 2 3 4 5 6 7\n7 8 9\n',
	mixed: '1 2 3\n4 5 6 7 8 9\n-1e2 abc .5x\n',
	empty: '',
};

// GCode

function gcode( text, splitLayer ) {

	const loader = new GCodeLoader();
	loader.splitLayer = splitLayer;
	const group = loader.parse( text );
	return {
		name: group.name,
		rotation: group.rotation.toArray().slice( 0, 3 ),
		children: group.children.map( ( child ) => ( {
			type: child.type,
			name: child.name,
			material: child.material.name,
			color: child.material.color.getHex(),
			...describeGeometry( child.geometry ),
		} ) ),
	};

}

const gcodeCases = {
	layers: 'G1 X1 Y1 Z0.2\nG1 X2 E1\nG1 X3 E2\nG1 Z0.4\nG1 X4 E2.5\ng0 x5 y6 f300\nG1 X6 E1\n',
	relative: 'G91\nG1 X1 Y1 E1\nG1 X1 E1\nM82\nG1 X1 E1\nG1 Y1 E3\nG90\nG1 X0 E4\nM83\nG1 X1 E1\nG1 X2 E1\nG91\nG1 X1 E0\n',
	set_position: 'G92 X5 E10\nG1 X6 E11\nG92 E0\nG1 X7 E1\nG92\nG1 Y1 E2 X1 X2\n',
	comments: '; header\nG1 X1 E1 ; to the right X9\nG1;\nG1 X2 E2;\r\nG1 X3 ;x\rE3\nG2 X1 Y1\nT0\n\n G1  X4\tE9 \n',
	malformed: 'G1 Xa E1\nG1 X1 Ebc\nG1 Z E3\nG1\n',
	empty: '',
};

// STL

function stl( data ) {

	const geometry = new STLLoader().parse( data );
	return {
		...describeGeometry( geometry ),
		groupNames: geometry.userData.groupNames ?? [],
		alpha: geometry.hasColors ? geometry.alpha : null,
	};

}

// Three requires 84 bytes of any file.
const pad = ' '.repeat( 84 );
const face = ( n, ...vs ) => `facet normal ${ n }\nouter loop\n${ vs.map( ( v ) => `vertex ${ v }\n` ).join( '' ) }endloop\nendfacet\n`;
const stlText = {
	solids: `solid first part\n${ face( '0 0 1', '0 0 0', '1 0 0', '0 1 0' ) }endsolid first part\nsolid\n${ face( '0 1 0', '1e1 -2.5E-1 +.5', '1. 2 3', '4 5 6' ) }endsolid\n`,
	no_name: `solid\n\nfacet${ face( '0 0 1', '0 0 0', '1 0 0', '0 1 0' ) }endsolid${ pad }`,
	// no normal keeps the last face's, two keep the second, and so do two or
	// four vertices
	malformed_faces: `solid x\n${ face( '0 0 1', '0 0 0', '1 0 0' ) }facet\nvertex 1 2 3\nendfacet\n${ face( '1 0 0\nnormal 0 1 0', '0 0 0', '1 0 0', '0 1 0', '4 4 4' ) }endsolid x\n`,
	// an empty float, one that is no number, and vertices the pattern skips
	malformed_floats: `solid x\n${ face( 'nan nan nan', 'nan 1 2', '1 2', '1,2,3', '1   x', '    x', '. + 5e', '1 2 3abc', '1\n2\r\n\t3' ) }endsolid x\n`,
	bom: `\ufeffsolid x\n${ face( '0 0 1', '0 0 0', '1 0 0', '0 1 0' ) }endsolid x\n`,
	unterminated: `solid x\n${ face( '0 0 1', '0 0 0', '1 0 0', '0 1 0' ) }`,
};

function binaryStl( header, faces, count = faces.length, tail = 0 ) {

	const bytes = Buffer.alloc( 84 + faces.length * 50 + tail );
	bytes.write( header, 'latin1' );
	bytes.writeUInt32LE( count, 80 );
	faces.forEach( ( [ floats, attribute ], i ) => {

		floats.forEach( ( v, j ) => bytes.writeFloatLE( v, 84 + i * 50 + j * 4 ) );
		bytes.writeUInt16LE( attribute, 84 + i * 50 + 48 );

	} );
	return bytes;

}

const floats = [ 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0 ];
const stlBinary = {
	plain: binaryStl( 'solid but binary all the same', [ [ floats, 7 ] ] ),
	trailing: binaryStl( 'not a s-o-l-i-d', [ [ floats, 0 ], [ floats.map( ( v ) => v + 0.1 ), 0 ] ], 2, 3 ),
	colors: binaryStl( 'COLOR=\xff\x80\x00\x40 COLOR=\x10\x20\x30\x80,MATERIAL=', [ [ floats, 0x8000 ], [ floats, 31 | 15 << 5 | 3 << 10 ] ] ),
	empty: binaryStl( '', [] ),
};

// MTL

const base = 'textures/';

function mtl( text, options ) {

	const urls = [];
	const manager = new THREE.LoadingManager();
	manager.addHandler( /./, { load( url ) {

		urls.push( url );
		const texture = new THREE.Texture();
		texture.name = url;
		return texture;

	} } );
	const creator = new MTLLoader( manager ).setMaterialOptions( options ).parse( text, base );
	const map = ( t ) => t && { url: t.name, repeat: t.repeat.toArray(), offset: t.offset.toArray(), wrap: [ t.wrapS, t.wrapT ], colorSpace: t.colorSpace };
	const materials = creator.getAsArray().map( ( m ) => ( {
		name: m.name,
		color: m.color.toArray(),
		specular: m.specular.toArray(),
		emissive: m.emissive.toArray(),
		shininess: m.shininess,
		opacity: m.opacity,
		transparent: m.transparent,
		side: m.side,
		bumpScale: m.bumpScale,
		displacementScale: m.displacementScale,
		displacementBias: m.displacementBias,
		maps: {
			map: map( m.map ),
			specularMap: map( m.specularMap ),
			emissiveMap: map( m.emissiveMap ),
			normalMap: map( m.normalMap ),
			bumpMap: map( m.bumpMap ),
			displacementMap: map( m.displacementMap ),
			alphaMap: map( m.alphaMap ),
		},
	} ) );
	return { urls, materials };

}

const mtlCases = {
	colors: { text: '# c\nKd 1 0 0\nnewmtl a\nKa 1 1 1\nKd 0.5 0.25 1\r\nKs 0.1\t0.2  0.3\nKe 0 1 0\nNs 96.5\nillum 2\nd 1\n\n  newmtl b c \nKD .8 .8 .8\nd 0.5\nTr 0.25\nnewmtl d\nTr 0\n' },
	maps: { text: 'newmtl a\nmap_Kd wood grain.png\nmap_Kd second.png\nmap_Ks -s 2 3 1 s.png\nmap_Ke -o 0.5 0.25 0 -s 4 5 6 e.png\nnorm n.png\nbump -bm 0.3 b.png\nmap_bump -bm 9 other.png\ndisp -mm 0.1 2 d.png\nmap_d d.png\nmap_unknown x.png\nmap_Kd\n' },
	order: { text: 'newmtl z\nKd 1 0 0\nnewmtl 10\nnewmtl 2\nnewmtl 02\nnewmtl a\nnewmtl z\nKs 0 0 0\n' },
	overwritten: { text: 'newmtl a\nTr 0.5\nd 0.75\nTr 0.125\nKd 1 1 1\nKd 0 0 0\n' },
	options: {
		text: 'newmtl a\nKd 255 51 0\nKs 0 0 0\nKe 0 0 0\nTr 0.75\nmap_Kd a.png\nnewmtl b\nTr 1\n',
		options: { side: THREE.DoubleSide, wrap: THREE.ClampToEdgeWrapping, normalizeRGB: true, ignoreZeroRGBs: true, invertTrProperty: true },
	},
};

const cases = ( inputs, run ) => Object.fromEntries( Object.entries( inputs ).map( ( [ name, input ] ) => [ name, run( input ) ] ) );
const files = ( names, run ) => Object.fromEntries( names.map( ( name ) => [ name, run( read( name ) ) ] ) );

const oracle = {
	xyz: {
		files: files( [ 'xyz/helix_201.xyz' ], ( bytes ) => xyz( decode( bytes ) ) ),
		synthetic: cases( xyzCases, ( text ) => ( { text, ...xyz( text ) } ) ),
	},
	gcode: {
		files: files( [ 'gcode/benchy.gcode', 'gcode/test_m82.gcode', 'gcode/test_m83.gcode' ], ( bytes ) => gcode( decode( bytes ), false ) ),
		synthetic: cases( gcodeCases, ( text ) => ( { text, whole: gcode( text, false ), split: gcode( text, true ) } ) ),
	},
	stl: {
		files: files( [ 'ascii/pr2_head_pan', 'ascii/pr2_head_tilt', 'ascii/slotted_disk', 'binary/colored', 'binary/pr2_head_pan', 'binary/pr2_head_tilt' ].map( ( name ) => `stl/${ name }.stl` ), ( bytes ) => stl( arrayBuffer( bytes ) ) ),
		synthetic: {
			...cases( stlText, ( text ) => ( { text, ...stl( arrayBuffer( Buffer.from( text ) ) ) } ) ),
			...cases( stlBinary, ( bytes ) => ( { hex: bytes.toString( 'hex' ), ...stl( arrayBuffer( bytes ) ) } ) ),
		},
	},
	mtl: {
		base,
		files: files( [ 'obj/female02/female02.mtl', 'obj/male02/male02.mtl', 'obj/walt/WaltHead.mtl' ], ( bytes ) => mtl( decode( bytes ) ) ),
		synthetic: cases( mtlCases, ( { text, options } ) => ( { text, ...mtl( text, options ) } ) ),
	},
};

fs.writeFileSync( new URL( './oracle.json', import.meta.url ), JSON.stringify( oracle, null, '\t' ) + '\n' );
fs.rmSync( tmp, { recursive: true } );
