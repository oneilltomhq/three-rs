// Regenerates `oracle.json` from three.js' own MTLLoader, STLLoader, XYZLoader,
// GCodeLoader, PCDLoader and VTKLoader, so `tests/loaders_text.rs` grades the Rust loaders against
// the JavaScript ones rather than against themselves.
//
//     node tests/text_loaders/gen.mjs   # THREE_JS_DIR, or ~/src/vendor/three.js
//
// `parse()` is pure work on a string or a buffer, so it runs under node, each
// loader copied to a temp file as `tests/obj/gen.mjs` does. MTLLoader's
// textures come from a LoadingManager handler that notes the URL and makes an
// empty texture.
//
// VTKLoader's XML half needs a DOMParser, so those files are parsed in Chrome:
// the one three's own `npm ci` downloads, or CHROME.
//
// Files of the vendor tree are named, not copied. Synthetic inputs are in the
// oracle, as text or as hex. Attributes are recorded as in
// `tests/obj/oracle.json`: a count, a hash of the Float32Array and its first
// values as bit patterns.

import fs from 'node:fs';
import http from 'node:http';
import os from 'node:os';
import path from 'node:path';
import zlib from 'node:zlib';
import { createRequire } from 'node:module';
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
const PCDLoader = await load( 'PCDLoader' );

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

// PCD

function pcd( data, littleEndian ) {

	const loader = new PCDLoader();
	loader.littleEndian = littleEndian;
	const points = loader.parse( data );
	const { size, sizeAttenuation, vertexColors } = points.material;
	return { ...describeGeometry( points.geometry ), material: { size, sizeAttenuation, vertexColors } };

}

const pcdHeader = ( fields, size, type, count, points, data ) => `# .PCD v.7\nVERSION .7\nFIELDS ${ fields }\nSIZE ${ size }\nTYPE ${ type }\n${ count && `COUNT ${ count }\n` }WIDTH ${ points }\nHEIGHT 1\nDATA ${ data }\n`;
const allFields = [ 'x y z _ rgb normal_x normal_y normal_z intensity label', '4 8 2 1 4 4 4 4 1 2', 'F F I U F F F F U I', '1 1 1 3 1 1 1 1 1 1' ];

const pcdText = {
	all_fields: pcdHeader( ...allFields, 2, 'ascii' ) + '1 2 3 9 9 9 4.2108e+06 0 0 1 0.5 -7\n-1 nan .5 9 9 9 2.3e-38 1 0 0 1 4294967297.9\n\n',
	integer_rgb: pcdHeader( 'rgb x', '4 4', 'U F', '', 1, 'ascii' ) + '16744448 1\n4278190335 2 3\n',
	crlf: ( pcdHeader( 'x y z', '4 4 4', 'F F F', '1 1 1', 1, 'ascii' ) + '1 2 3\n4 5\n' ).replaceAll( '\n', '\r\n' ),
	only_label: pcdHeader( 'label', '4', 'U', '1', 1, 'ascii' ) + '3\nx\n',
	lower_case: 'version .7\nfields x y z\nsize 4 4 4\ntype F F F\npoints 1\ndata ascii\n1 2 3\n',
	unknown_data: pcdHeader( 'x y z', '4 4 4', 'F F F', '', 1, 'ASCII' ) + '1 2 3\n',
};

function pcdRow( view, at, values, little ) {

	view.setFloat32( at, values[ 0 ], little );
	view.setFloat64( at + 4, values[ 1 ], little );
	view.setInt16( at + 12, values[ 2 ], little );
	[ 10, 128, 255, 0 ].forEach( ( v, i ) => view.setUint8( at + 17 + i, v ) );
	[ 0, 0.6, 0.8 ].forEach( ( v, i ) => view.setFloat32( at + 21 + i * 4, v, little ) );
	view.setUint8( at + 33, values[ 3 ] );
	view.setInt16( at + 34, values[ 4 ], little );

}

function pcdBinary( little ) {

	const bytes = new Uint8Array( 36 * 2 + 5 );
	const view = new DataView( bytes.buffer );
	pcdRow( view, 0, [ 1.5, 0.1, - 300, 200, - 2 ], little );
	pcdRow( view, 36, [ - 1.5, 1e300, 301, 1, 3 ], little );
	return Buffer.concat( [ Buffer.from( pcdHeader( ...allFields, 2, 'binary' ) ), bytes ] );

}

// LZF by hand: a literal run, a short match that overlaps itself, a long one.
function pcdCompressed() {

	const values = Buffer.alloc( 12 );
	[ 1, 2, 3 ].forEach( ( v, i ) => values.writeFloatLE( v, i * 4 ) );
	const lzf = Buffer.from( [ 11, ...values, 1 << 5, 3, 7 << 5, 11, 11, 7 << 5 | 0, 0, 0 ] );
	const length = 12 + 3 + 20 + 9;
	const sizes = Buffer.alloc( 8 );
	sizes.writeUInt32LE( lzf.length, 0 );
	sizes.writeUInt32LE( length, 4 );
	return Buffer.concat( [ Buffer.from( pcdHeader( 'x y z', '4 4 4', 'F F I', '1 1 1', 3, 'binary_compressed' ) ), sizes, lzf ] );

}

const pcdBytes = {
	little_endian: [ pcdBinary( true ), true ],
	big_endian: [ pcdBinary( false ), false ],
	compressed: [ pcdCompressed(), true ],
};

// VTK

// Upstream reads 250 bytes for the kind of file, and throws on a shorter file.
const padding = `# ${ 'x'.repeat( 250 ) }`;
const vtkHeader = ( kind ) => `# vtk DataFile Version 3.0\n${ padding.slice( 2, 192 ) }\n${ kind }\nDATASET POLYDATA\n`;
const square = 'POINTS 4 float\n0 0 0 1 0 0\n1 1 0\n0 1 0\n';
const vtkText = {
	polygons: vtkHeader( 'ASCII' ) + square + 'POLYGONS 3 13\n4 0 1 2 3\n3 0 2 3\n2 0 1\n\nPOINT_DATA 4\nNORMALS n float\n0 0 1\n0 1 0 1 0 0\n0 0 -1\n',
	strips: vtkHeader( 'ASCII' ) + square + 'TRIANGLE_STRIPS 1 5\n4 0 1 3 2\n',
	point_colors: vtkHeader( 'ASCII' ) + square + 'POLYGONS 1 4\r\n3 0 1 2\r\nPOINT_DATA 4\nCOLOR_SCALARS c 3\n1 0 0\n0 0.5 0\n0 0 1\n.2 .2 .2\n',
	cell_colors: vtkHeader( 'ASCII' ) + square + 'POLYGONS 2 8\n3 0 1 2\n3 0 2 3\nCELL_DATA 2\nCOLOR_SCALARS c 3\n1 0.5 0\n0 0 1\nLOOKUP_TABLE default\n',
	both_data: vtkHeader( 'ASCII' ) + square + 'POLYGONS 1 4\n3 0 1 2\nCELL_DATA 1\nSCALARS s float 1\nLOOKUP_TABLE default\n5\nPOINT_DATA 4\nCOLOR_SCALARS c 3\n1 0 0 0 0.5 0 0 0 1 .2 .2 .2\nNORMALS n float\n0 0 1 0 0 1 0 0 1\n0 0 1\n',
	only_points: vtkHeader( 'ASCII' ) + square,
};

const be = ( values, write ) => {

	const bytes = Buffer.alloc( values.length * 4 );
	values.forEach( ( v, i ) => bytes[ write ]( v, i * 4 ) );
	return bytes;

};

const bytesOf = ( ...parts ) => Buffer.concat( parts.map( ( part ) => typeof part === 'string' ? Buffer.from( part ) : part ) );
const squareXYZ = [ 0, 0, 0, 1, 0, 0, 1, 1, 0, 0, 1, 0.1 ];
const squareNormals = [ 0, 0, 1, 0, 0, 1, 0, 1, 0, 1, 0, 0 ];
const vtkBinary = {
	binary_polygons: bytesOf( vtkHeader( 'BINARY' ), 'POINTS 4 float\n', be( squareXYZ, 'writeFloatBE' ), '\nPOLYGONS 2 9\n', be( [ 4, 0, 1, 2, 3, 3, 0, 2, 3 ], 'writeInt32BE' ), '\nPOINT_DATA 4\nNORMALS n float\n', be( squareNormals, 'writeFloatBE' ), '\n' ),
	binary_strips: bytesOf( vtkHeader( 'BINARY' ), 'POINTS 4 float\n', be( squareXYZ, 'writeFloatBE' ), '\nTRIANGLE_STRIPS 2 9\n', be( [ 4, 0, 1, 3, 2, 3, 0, 1, 2 ], 'writeInt32BE' ), '\n' ),
};

const f32 = ( values ) => Buffer.from( new Float32Array( values ).buffer );
const i32 = ( values ) => Buffer.from( new Int32Array( values ).buffer );
const i64 = ( values ) => Buffer.from( new BigInt64Array( values.map( BigInt ) ).buffer );
const head = ( values, type ) => ( type === 'UInt64' ? Buffer.from( new BigUint64Array( values.map( BigInt ) ).buffer ) : Buffer.from( new Uint32Array( values ).buffer ) );
const plain = ( type ) => ( bytes ) => Buffer.concat( [ head( [ bytes.length ], type ), bytes ] ).toString( 'base64' );
const deflated = ( type, blockSize = 16 ) => ( bytes ) => {

	const blocks = [];
	for ( let i = 0; i < bytes.length; i += blockSize ) blocks.push( zlib.deflateSync( bytes.subarray( i, i + blockSize ) ) );
	return head( [ blocks.length, blockSize, bytes.length % blockSize, ...blocks.map( ( b ) => b.length ) ], type ).toString( 'base64' ) + Buffer.concat( blocks ).toString( 'base64' );

};

function vtp( { attributes = '', encode, integers = 'Int32', faces = 'Polys', connectivity = [ 0, 1, 2, 3, 0, 2, 3 ], offsets = [ 4, 7 ], appended = false } ) {

	const chunks = [];
	let length = 0;
	const array = ( name, type, components, values ) => {

		let format = 'ascii', content = `\n  ${ values.join( ' ' ) }\n `, offset = '';
		if ( encode ) {

			content = encode( type === 'Float32' ? f32( values ) : type === 'Int64' ? i64( values ) : i32( values ) );
			format = 'binary';

		}

		if ( appended ) {

			chunks.push( content );
			offset = ` offset="${ length }"`;
			length += content.length;
			format = 'appended';
			content = '';

		}

		return `<DataArray type="${ type }" Name="${ name }" NumberOfComponents="${ components }" format="${ format }"${ offset }>${ content }</DataArray>\n`;

	};

	const count = ( name ) => name === faces ? offsets.length : 0;
	return `<?xml version="1.0"?>
<!-- ${ padding.slice( 2 ) } -->
<VTKFile type="PolyData" version="1.0" byte_order="LittleEndian"${ attributes }>
<PolyData>
<Piece NumberOfPoints="4" NumberOfVerts="0" NumberOfLines="0" NumberOfStrips="${ count( 'Strips' ) }" NumberOfPolys="${ count( 'Polys' ) }">
<PointData Scalars="s" Normals="n">
${ array( 's', 'Float32', 1, [ 1, 2, 3, 4 ] ) }${ array( 'n', 'Float32', 3, squareNormals ) }</PointData>
<Points>
${ array( 'Points', 'Float32', 3, squareXYZ ) }</Points>
<${ faces }>
${ array( 'connectivity', integers, 1, connectivity ) }${ array( 'offsets', integers, 1, offsets ) }</${ faces }>
</Piece>
</PolyData>
${ appended ? `<AppendedData encoding="base64">\n_${ chunks.join( '' ) }\n</AppendedData>\n` : '' }</VTKFile>
`;

}

const compressor = ' compressor="vtkZLibDataCompressor"';
const vtkXml = {
	xml_ascii: vtp( {} ),
	xml_ascii_int64: vtp( { integers: 'Int64' } ),
	xml_strip: vtp( { faces: 'Strips', connectivity: [ 0, 1, 3, 2 ], offsets: [ 4 ] } ),
	xml_strips: vtp( { faces: 'Strips', connectivity: [ 0, 1, 3, 2, 1, 2, 3 ], offsets: [ 4, 7 ] } ),
	xml_binary: vtp( { attributes: ' header_type="UInt32"', encode: plain( 'UInt32' ) } ),
	xml_binary_int64: vtp( { attributes: ' header_type="UInt64"', encode: plain( 'UInt64' ), integers: 'Int64' } ),
	xml_compressed: vtp( { attributes: ` header_type="UInt32"${ compressor }`, encode: deflated( 'UInt32' ) } ),
	xml_compressed_int64: vtp( { attributes: ` header_type="UInt64"${ compressor }`, encode: deflated( 'UInt64', 24 ), integers: 'Int64' } ),
	xml_appended: vtp( { attributes: ' header_type="UInt32"', encode: plain( 'UInt32' ), appended: true } ),
	xml_appended_compressed: vtp( { attributes: ` header_type="UInt32"${ compressor }`, encode: deflated( 'UInt32' ), appended: true } ),
};

// All of VTK in Chrome, for one path. Each case goes over as base64 and comes
// back as the arrays.
async function vtkInChrome( inputs ) {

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
		return await page.evaluate( async ( inputs ) => {

			const { VTKLoader } = await import( '/examples/jsm/loaders/VTKLoader.js' );
			return inputs.map( ( base64 ) => {

				const geometry = new VTKLoader().parse( Uint8Array.from( atob( base64 ), ( c ) => c.charCodeAt( 0 ) ).buffer );
				const attributes = Object.entries( geometry.attributes ).map( ( [ name, { array, itemSize } ] ) => [ name, itemSize, Array.from( new Uint32Array( array.buffer, array.byteOffset, array.length ) ) ] );
				return { attributes, index: geometry.index && Array.from( geometry.index.array ) };

			} );

		}, inputs.map( ( bytes ) => bytes.toString( 'base64' ) ) );

	} finally {

		await browser.close();
		server.close();

	}

}

const vtkInputs = Object.entries( { ...vtkText, ...vtkBinary, ...vtkXml } );
const vtkOutputs = await vtkInChrome( vtkInputs.map( ( [ , input ] ) => Buffer.from( input ) ) );
const vtk = Object.fromEntries( vtkInputs.map( ( [ name, input ], i ) => {

	const geometry = new THREE.BufferGeometry();
	const { attributes, index } = vtkOutputs[ i ];
	for ( const [ attribute, itemSize, words ] of attributes ) geometry.setAttribute( attribute, new THREE.BufferAttribute( new Float32Array( new Uint32Array( words ).buffer ), itemSize ) );
	return [ name, { ...( typeof input === 'string' ? { text: input } : { hex: input.toString( 'hex' ) } ), index, ...describeGeometry( geometry ) } ];

} ) );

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
	pcd: {
		files: files( [ 'ascii/simple', 'binary/Zaghetto', 'binary/Zaghetto_8bit', 'binary_compressed/pcl_logo' ].map( ( name ) => `pcd/${ name }.pcd` ), ( bytes ) => pcd( arrayBuffer( bytes ), true ) ),
		synthetic: {
			...cases( pcdText, ( text ) => ( { text, littleEndian: true, ...pcd( arrayBuffer( Buffer.from( text ) ), true ) } ) ),
			...cases( pcdBytes, ( [ bytes, littleEndian ] ) => ( { hex: bytes.toString( 'hex' ), littleEndian, ...pcd( arrayBuffer( bytes ), littleEndian ) } ) ),
		},
	},
	vtk: { synthetic: vtk },
	mtl: {
		base,
		files: files( [ 'obj/female02/female02.mtl', 'obj/male02/male02.mtl', 'obj/walt/WaltHead.mtl' ], ( bytes ) => mtl( decode( bytes ) ) ),
		synthetic: cases( mtlCases, ( { text, options } ) => ( { text, ...mtl( text, options ) } ) ),
	},
};

fs.writeFileSync( new URL( './oracle.json', import.meta.url ), JSON.stringify( oracle, null, '\t' ) + '\n' );
fs.rmSync( tmp, { recursive: true } );
