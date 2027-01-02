// Runs three.js' own core helpers (`src/helpers/`), and the addon helpers that
// need no WebGL (`examples/jsm/helpers/`), under node and prints, as
// JSON, what each one builds: for every scenario and stage, the helper's
// scene-graph subtree with each node's type, transform, matrices, geometry
// (every attribute array and the index) and material settings.
// `tests/helpers_core.rs` builds the same helpers in the port with the same
// inputs and compares the two node for node.
//
//   node tools/helpers_reference.mjs [three.js checkout]
//
// The checkout defaults to $THREE_JS_DIR, then ~/src/vendor/three.js, as
// `three_rs::testing::three_js_dir()` does. Nothing is written: the test reads
// stdout, so the comparison is always against the pinned three.js itself.
//
// The helpers need no DOM and no renderer, so the classes are taken straight
// from the checkout's ES build. "Rendering" is `root.updateMatrixWorld()`,
// which is where `Box3Helper`, `PlaneHelper` and `SkeletonHelper` run their
// `updateMatrixWorld` overrides. `ViewHelper` is the exception: it draws its
// discs on a 2D canvas, which is a stub here, and its `render()` is given a
// renderer that only records the viewport.
//
// Each scenario's inputs are spelled out here and again in the Rust test; a
// change to one is a change to both.

import * as os from 'os';
import * as path from 'path';
import { pathToFileURL } from 'url';

const threeDir = process.argv[ 2 ] || process.env.THREE_JS_DIR || path.join( os.homedir(), 'src/vendor/three.js' );
const THREE = await import( pathToFileURL( path.join( threeDir, 'build/three.module.js' ) ).href );

const jsm = ( file ) => import( pathToFileURL( path.join( threeDir, 'examples/jsm', file ) ).href );

// The port tracks three.js r188, the pinned release; another revision's
// helpers are not the reference.
if ( THREE.REVISION !== '188' ) throw new Error( `expected three.js r188, ${ threeDir } is r${ THREE.REVISION }` );

const {
	Object3D, Group, Bone, Mesh, SkinnedMesh, Skeleton, Vector3, Box3, Plane, Color,
	BoxGeometry, SphereGeometry, MeshBasicMaterial,
	DirectionalLight, HemisphereLight, PointLight, SpotLight,
	AxesHelper, ArrowHelper, BoxHelper, Box3Helper, PlaneHelper, PolarGridHelper,
	DirectionalLightHelper, HemisphereLightHelper, PointLightHelper, SpotLightHelper, SkeletonHelper,
	CameraHelper, PerspectiveCamera, OrthographicCamera, WebGPUCoordinateSystem,
	AnimationClip, VectorKeyframeTrack, InterpolateSmooth, Ray, Sphere, Float32BufferAttribute,
} = THREE;

// The addons import 'three', which is this package's own name inside the
// checkout and so resolves to the build above.
const { AnimationPathHelper } = await jsm( 'helpers/AnimationPathHelper.js' );
const { OctreeHelper } = await jsm( 'helpers/OctreeHelper.js' );
const { RapierHelper } = await jsm( 'helpers/RapierHelper.js' );
const { VertexNormalsHelper } = await jsm( 'helpers/VertexNormalsHelper.js' );
const { VertexTangentsHelper } = await jsm( 'helpers/VertexTangentsHelper.js' );
const { ViewHelper } = await jsm( 'helpers/ViewHelper.js' );
const { Octree } = await jsm( 'math/Octree.js' );
const { Capsule } = await jsm( 'math/Capsule.js' );

function material( m ) {

	if ( ! m ) return null;

	return {
		// `LineBasicMaterial` or `MeshBasicMaterial`: the test derives the
		// port's side of this from the material's kind and the field that
		// tells its constructors apart.
		type: m.type,
		side: m.side,
		color: [ m.color.r, m.color.g, m.color.b ],
		opacity: m.opacity,
		transparent: m.transparent,
		depthTest: m.depthTest,
		depthWrite: m.depthWrite,
		vertexColors: m.vertexColors,
		wireframe: m.wireframe === true,
		fog: m.fog,
		toneMapped: m.toneMapped,
		// `PointsMaterial` alone.
		...( m.isPointsMaterial ? { size: m.size, sizeAttenuation: m.sizeAttenuation } : {} ),
	};

}

function geometry( g ) {

	if ( ! g ) return null;

	const attributes = {};
	for ( const name of Object.keys( g.attributes ).sort() ) {

		const attribute = g.attributes[ name ];
		attributes[ name ] = { itemSize: attribute.itemSize, array: Array.from( attribute.array ) };

	}

	return { index: g.index ? Array.from( g.index.array ) : null, attributes };

}

function dump( object ) {

	return {
		type: object.type,
		visible: object.visible,
		matrixAutoUpdate: object.matrixAutoUpdate,
		position: object.position.toArray(),
		quaternion: object.quaternion.toArray(),
		scale: object.scale.toArray(),
		matrix: object.matrix.toArray(),
		matrixWorld: object.matrixWorld.toArray(),
		// Every sprite shares three's one interleaved quad.
		geometry: object.isSprite ? null : geometry( object.geometry ),
		// Only what draws: `HemisphereLightHelper` also keeps its octahedron's
		// material as `this.material` on the plain `Object3D`, which the port
		// leaves on the mesh (the scenario checks the two are one object).
		material: object.isMesh || object.isLine || object.isPoints || object.isSprite ? material( object.material ) : null,
		children: object.children.map( dump ),
	};

}

// A parent with a transform of its own, so every helper's world matrix is a
// product and not just its local matrix.
function transformedRoot() {

	const root = new Object3D();
	root.position.set( 0.25, - 1, 2 );
	root.rotation.set( 0.1, 0.2, 0.3 );
	root.scale.set( 1.5, 1.5, 1.5 );
	return root;

}

const scenarios = {};

// AxesHelper -----------------------------------------------------------------

scenarios.axes_default = ( () => {

	const helper = new AxesHelper();
	return { built: dump( helper ) };

} )();

scenarios.axes_colors = ( () => {

	const helper = new AxesHelper( 2.5 );
	const built = dump( helper );
	helper.setColors( 0x123456, 0xabcdef, 0xff8800 );
	return { built, colored: dump( helper ) };

} )();

// ArrowHelper ----------------------------------------------------------------

scenarios.arrow_default = ( () => {

	const root = transformedRoot();
	const helper = new ArrowHelper();
	root.add( helper );
	root.updateMatrixWorld();
	return { built: dump( helper ) };

} )();

scenarios.arrow_full = ( () => {

	const root = transformedRoot();
	const dir = new Vector3( 1, 2, 3 ).normalize();
	const helper = new ArrowHelper( dir, new Vector3( 1, - 2, 0.5 ), 3, 0x00ff88, 0.7, 0.4 );
	root.add( helper );
	root.updateMatrixWorld();
	const built = dump( helper );

	helper.setLength( 5 );
	helper.setColor( 0x112233 );
	helper.setDirection( new Vector3( - 1, 0.5, 0.25 ).normalize() );
	root.updateMatrixWorld();

	return { built, changed: dump( helper ) };

} )();

scenarios.arrow_up = ( () => {

	const helper = new ArrowHelper( new Vector3( 0, 1, 0 ) );
	helper.updateMatrixWorld();
	return { built: dump( helper ) };

} )();

scenarios.arrow_down = ( () => {

	const helper = new ArrowHelper( new Vector3( 0, - 1, 0 ), new Vector3( 0, 0, 0 ), 2 );
	helper.updateMatrixWorld();
	return { built: dump( helper ) };

} )();

// BoxHelper ------------------------------------------------------------------

scenarios.box_helper = ( () => {

	const root = transformedRoot();
	const group = new Group();
	group.position.set( - 1, 0, 0 );
	const mesh = new Mesh( new BoxGeometry( 1, 2, 3 ), new MeshBasicMaterial() );
	mesh.position.set( 1, 2, 3 );
	mesh.rotation.set( 0.3, 0.4, 0.5 );
	mesh.scale.set( 1, 2, 0.5 );
	group.add( mesh );
	root.add( group );

	// Built before the root's first update: `expandByObject()` updates only
	// the object's own world matrix, so the group's is still the identity.
	const helper = new BoxHelper( mesh, 0xff0000 );
	root.add( helper );
	root.updateMatrixWorld();
	const built = dump( helper );

	mesh.position.set( - 2, 0, 1 );
	helper.update();
	root.updateMatrixWorld();
	const moved = dump( helper );

	const sphere = new Mesh( new SphereGeometry(), new MeshBasicMaterial() );
	sphere.position.set( 0, 3, 0 );
	root.add( sphere );
	root.updateMatrixWorld();
	helper.setFromObject( sphere );

	return { built, moved, sphere: dump( helper ) };

} )();

scenarios.box_helper_no_object = ( () => {

	// Every BoxHelper shares the module's `_box`, so one built with no object
	// draws whatever box the last `update()` measured. Measure one here, so
	// the scenario does not depend on the ones before it.
	const seed = new Mesh( new BoxGeometry( 2, 1, 0.5 ), new MeshBasicMaterial() );
	seed.position.set( 1, - 1, 2 );
	new BoxHelper( seed );

	const helper = new BoxHelper( undefined, 0x00ff00 );
	const built = dump( helper );

	const sphere = new Mesh( new SphereGeometry( 0.5 ), new MeshBasicMaterial() );
	sphere.position.set( - 2, 0, 1 );
	helper.setFromObject( sphere );

	return { built, set: dump( helper ) };

} )();

// Box3Helper -----------------------------------------------------------------

scenarios.box3_helper = ( () => {

	const root = transformedRoot();
	const box = new Box3( new Vector3( - 1, 0, 2 ), new Vector3( 3, 4, 5 ) );
	const helper = new Box3Helper( box, 0x00ffff );
	root.add( helper );
	const built = dump( helper );

	root.updateMatrixWorld();
	const updated = dump( helper );

	box.min.set( 0, - 2, - 1 );
	box.max.set( 0.5, 2, 1 );
	root.updateMatrixWorld();
	const resized = dump( helper );

	// The override called directly, forced, as a caller outside the
	// traversal would.
	box.min.set( - 3, - 1, 0 );
	box.max.set( - 1, 1, 4 );
	helper.updateMatrixWorld( true );

	return { built, updated, resized, forced: dump( helper ) };

} )();

// PlaneHelper ----------------------------------------------------------------

scenarios.plane_helper = ( () => {

	const root = transformedRoot();
	const plane = new Plane( new Vector3( 1, 1, 0 ).normalize(), - 2 );
	const helper = new PlaneHelper( plane, 3, 0xff00ff );
	root.add( helper );
	root.updateMatrixWorld();
	const updated = dump( helper );

	plane.normal.set( 0, 0, 1 );
	plane.constant = 1.5;
	helper.size = 2;
	root.updateMatrixWorld();
	const changed = dump( helper );

	// The override called directly, forced: the child mesh comes along.
	plane.normal.set( 0, - 1, 1 ).normalize();
	plane.constant = 0.5;
	helper.updateMatrixWorld( true );

	return { updated, changed, forced: dump( helper ) };

} )();

// PolarGridHelper ------------------------------------------------------------

scenarios.polar_default = { built: dump( new PolarGridHelper() ) };
scenarios.polar_custom = { built: dump( new PolarGridHelper( 5, 6, 3, 12, 0xff0000, 0x00ff00 ) ) };
scenarios.polar_one_sector = { built: dump( new PolarGridHelper( 2, 1, 2, 8 ) ) };

// DirectionalLightHelper -----------------------------------------------------

scenarios.directional = ( () => {

	const root = transformedRoot();
	const light = new DirectionalLight( 0xffaa33, 2 );
	light.position.set( 5, 10, 7.5 );
	light.target.position.set( 1, 0, - 2 );
	root.add( light );

	const helper = new DirectionalLightHelper( light, 2 );
	root.add( helper );
	root.updateMatrixWorld();
	const built = dump( helper );

	light.color.set( 0x3366ff );
	light.position.set( - 3, 4, 1 );
	helper.update();
	root.updateMatrixWorld();

	return { built, updated: dump( helper ) };

} )();

scenarios.directional_colored = ( () => {

	const root = new Object3D();
	const light = new DirectionalLight();
	root.add( light );

	const helper = new DirectionalLightHelper( light, undefined, 0xaabbcc );
	root.add( helper );
	root.updateMatrixWorld();

	return { built: dump( helper ) };

} )();

// HemisphereLightHelper ------------------------------------------------------

scenarios.hemisphere = ( () => {

	const root = transformedRoot();
	const light = new HemisphereLight( 0x123456, 0xabc012, 0.6 );
	light.position.set( 2, 3, - 1 );
	root.add( light );

	const helper = new HemisphereLightHelper( light, 1.5 );
	if ( helper.material !== helper.children[ 0 ].material ) throw new Error( 'HemisphereLightHelper.material is not its mesh\'s' );
	root.add( helper );
	root.updateMatrixWorld();
	const built = dump( helper );

	light.color.set( 0xff0000 );
	light.groundColor.set( 0x0000ff );
	light.position.set( 0, - 1, 1 );
	helper.update();
	root.updateMatrixWorld();

	return { built, updated: dump( helper ) };

} )();

scenarios.hemisphere_colored = ( () => {

	const root = new Object3D();
	const light = new HemisphereLight( 0x123456, 0xabc012, 0.6 );
	root.add( light );

	const helper = new HemisphereLightHelper( light, 1, 0xabc012 );
	root.add( helper );
	root.updateMatrixWorld();

	return { built: dump( helper ) };

} )();

// PointLightHelper -----------------------------------------------------------

scenarios.point = ( () => {

	const root = transformedRoot();
	const light = new PointLight( 0x00ff00, 1, 100 );
	light.position.set( 1, 2, 3 );
	root.add( light );

	const helper = new PointLightHelper( light, 0.5 );
	root.add( helper );
	root.updateMatrixWorld();
	const built = dump( helper );

	light.color.set( 0xff00ff );
	helper.update();
	root.updateMatrixWorld();

	return { built, updated: dump( helper ) };

} )();

scenarios.point_colored = ( () => {

	const root = new Object3D();
	const light = new PointLight( 0x00ff00 );
	root.add( light );

	const helper = new PointLightHelper( light, 1, 0xaaaaaa );
	root.add( helper );
	root.updateMatrixWorld();

	return { built: dump( helper ) };

} )();

// SpotLightHelper ------------------------------------------------------------

scenarios.spot = ( () => {

	const root = transformedRoot();
	const light = new SpotLight( 0xff8844, 1 );
	light.position.set( 3, 5, 2 );
	light.target.position.set( 0, 0, - 1 );
	light.angle = 0.4;
	light.distance = 20;
	root.add( light );

	// Built with no parent, so `update()` copies the light's world matrix;
	// after `root.add()` the next `update()` takes the parent's out of it.
	const helper = new SpotLightHelper( light );
	root.add( helper );
	root.updateMatrixWorld();
	const built = dump( helper );

	helper.update();
	root.updateMatrixWorld();

	return { built, updated: dump( helper ) };

} )();

scenarios.spot_colored = ( () => {

	const light = new SpotLight( 0xffffff );
	const helper = new SpotLightHelper( light, 0x00ffff );
	helper.updateMatrixWorld();

	return { built: dump( helper ) };

} )();

// SkeletonHelper -------------------------------------------------------------

function skeleton() {

	const root = transformedRoot();
	const character = new Group();
	character.position.set( 0, 1, 0 );
	root.add( character );

	const b0 = new Bone();
	b0.position.set( 0, 1, 0 );
	character.add( b0 );

	const b1 = new Bone();
	b1.position.set( 0, 1, 0.5 );
	b1.rotation.set( 0, 0, 0.3 );
	b0.add( b1 );

	const b2 = new Bone();
	b2.position.set( 0.5, 1, 0 );
	b1.add( b2 );

	const b3 = new Bone();
	b3.position.set( - 1, 0.5, 0 );
	b0.add( b3 );

	// A bone under a non-bone: in the list, but no segment to its parent.
	const holder = new Object3D();
	holder.position.set( 0, 0, 1 );
	b1.add( holder );
	const b4 = new Bone();
	b4.position.set( 0, 0.5, 0 );
	holder.add( b4 );

	return { root, character, b0, b1 };

}

scenarios.skeleton = ( () => {

	const { root, character, b1 } = skeleton();
	const helper = new SkeletonHelper( character );
	root.add( helper );
	root.updateMatrixWorld();
	const built = dump( helper );

	b1.rotation.set( 0.5, 0, - 0.2 );
	root.updateMatrixWorld();
	const posed = dump( helper );

	// Outside the root's traversal: the bones and the character are brought
	// up to date on their own, then the override is called directly. The
	// helper's `matrix` is the character's `matrixWorld` and it never
	// updates its own matrix, so unforced its `matrixWorld` stays where it
	// was; forced, it follows the character.
	character.position.set( 0.5, 1, - 0.5 );
	b1.rotation.set( - 0.4, 0.2, 0 );
	character.updateMatrixWorld();
	helper.updateMatrixWorld( false );
	const unforced = dump( helper );
	helper.updateMatrixWorld( true );

	return { built, posed, unforced, forced: dump( helper ) };

} )();

scenarios.skeleton_bone_root = ( () => {

	const { root, b0 } = skeleton();
	const helper = new SkeletonHelper( b0 );
	root.add( helper );
	root.updateMatrixWorld();

	return { built: dump( helper ) };

} )();

scenarios.skeleton_skinned = ( () => {

	const root = transformedRoot();
	const mesh = new SkinnedMesh( new BoxGeometry( 1, 3, 1 ), new MeshBasicMaterial() );
	mesh.position.set( 0.5, 0, - 1 );
	mesh.rotation.set( 0, 0.4, 0 );
	root.add( mesh );

	const b0 = new Bone();
	b0.position.set( 0, - 1.5, 0 );
	const b1 = new Bone();
	b1.position.set( 0, 1.5, 0 );
	b1.rotation.set( 0.2, 0, 0 );
	const b2 = new Bone();
	b2.position.set( 0, 1.5, 0.25 );
	b0.add( b1 );
	b1.add( b2 );
	mesh.add( b0 );
	mesh.bind( new Skeleton( [ b0, b1, b2 ] ) );

	const helper = new SkeletonHelper( mesh );
	root.add( helper );
	root.updateMatrixWorld();
	const built = dump( helper );

	helper.setColors( new Color( 0xff8800 ), new Color( 0x8800ff ) );
	const colored = dump( helper );

	b1.rotation.set( - 0.3, 0.1, 0.2 );
	root.updateMatrixWorld();

	return { built, colored, posed: dump( helper ) };

} )();

// CameraHelper ---------------------------------------------------------------

function cameraHelper( camera ) {

	const root = transformedRoot();
	camera.coordinateSystem = WebGPUCoordinateSystem;
	camera.updateProjectionMatrix();
	camera.position.set( 1, 2, 3 );
	camera.lookAt( 0, 0, 0 );
	camera.updateMatrixWorld();
	const helper = new CameraHelper( camera );
	root.add( helper );
	root.updateMatrixWorld();
	const built = dump( helper );

	camera.zoom = 2;
	camera.updateProjectionMatrix();
	helper.update();
	helper.setColors( ...[ 0x112233, 0x445566, 0x778899, 0xaabbcc, 0xddeeff ].map( ( hex ) => new Color( hex ) ) );

	return { built, updated: dump( helper ) };

}

scenarios.camera_perspective = cameraHelper( new PerspectiveCamera( 60, 1.5, 0.5, 20 ) );
scenarios.camera_orthographic = cameraHelper( new OrthographicCamera( - 2, 3, 1.5, - 1, 0.5, 20 ) );

// VertexNormalsHelper, VertexTangentsHelper ----------------------------------

function vertexHelper( Helper, ...args ) {

	const root = transformedRoot();
	const box = new BoxGeometry( 1, 2, 3 );
	// The port has no `computeTangents()`; any vectors do.
	const tangents = [];
	for ( let i = 0; i < 24; i ++ ) tangents.push( i % 3 - 1, i % 5 * 0.25, 0.5, 1 );
	box.setAttribute( 'tangent', new Float32BufferAttribute( tangents, 4 ) );
	const mesh = new Mesh( box, new MeshBasicMaterial() );
	mesh.position.set( 1, 2, 3 );
	mesh.rotation.set( 0.3, 0.4, 0.5 );
	mesh.scale.set( 1, 2, 0.5 );
	root.add( mesh );
	root.updateMatrixWorld();

	const helper = new Helper( mesh, ...args );
	helper.updateMatrixWorld();
	const built = dump( helper );

	mesh.position.set( - 2, 0, 1 );
	mesh.scale.set( - 1, 1, 3 );
	helper.size = 0.5;
	helper.update();

	return { built, moved: dump( helper ) };

}

scenarios.vertex_normals = vertexHelper( VertexNormalsHelper );
scenarios.vertex_normals_colored = vertexHelper( VertexNormalsHelper, 2.5, 0x3366ff );
scenarios.vertex_tangents = vertexHelper( VertexTangentsHelper );
scenarios.vertex_tangents_colored = vertexHelper( VertexTangentsHelper, 2.5, 0x3366ff );

// AnimationPathHelper --------------------------------------------------------

// The track is named for the object's uuid here and its name in the port.
function animatedObject( interpolation ) {

	const root = transformedRoot();
	const parent = new Group();
	parent.position.set( 0, 1, 0 );
	parent.rotation.set( 0, 0.5, 0 );
	const object = new Object3D();
	parent.add( object );
	root.add( parent );
	const track = new VectorKeyframeTrack( object.uuid + '.position', [ 0, 0.5, 2 ], [ 0, 0, 0, 1, 2, 3, - 1, 4, 0.5 ], interpolation );
	const clip = new AnimationClip( 'move', - 1, [ new VectorKeyframeTrack( object.uuid + '.scale', [ 0 ], [ 1, 1, 1 ] ), track ] );
	return { root, parent, object, clip };

}

scenarios.animation_path = ( () => {

	const { root, parent, object, clip } = animatedObject();
	const helper = new AnimationPathHelper( root, clip, object );
	root.add( helper );
	root.updateMatrixWorld();
	const built = dump( helper );

	parent.position.set( 2, 0, - 1 );
	helper.setColor( 0x123456 );
	helper.setMarkerColor( 0xabcdef );
	root.updateMatrixWorld();

	return { built, moved: dump( helper ) };

} )();

scenarios.animation_path_options = ( () => {

	const { root, object, clip } = animatedObject( InterpolateSmooth );
	const markers = new AnimationPathHelper( root, clip, object, { color: 0x0000ff, markerColor: 0xffff00, divisions: 7, markerSize: 9 } );
	markers.updateMatrixWorld();
	const line = new AnimationPathHelper( root, clip, object, { divisions: 3, showMarkers: false } );
	line.updateMatrixWorld();

	return { markers: dump( markers ), line: dump( line ) };

} )();

scenarios.animation_path_no_track = ( () => {

	const { root, clip } = animatedObject();
	const warn = console.warn;
	console.warn = () => {};
	const helper = new AnimationPathHelper( root, clip, new Object3D() );
	console.warn = warn;
	root.add( helper );
	root.updateMatrixWorld();

	return { built: dump( helper ) };

} )();

// RapierHelper ---------------------------------------------------------------

scenarios.rapier = ( () => {

	const world = { debugRender: () => ( {
		vertices: new Float32Array( [ 0, 0, 0, 1, 2, 3, 1, 2, 3, - 1, 0, 0.5 ] ),
		colors: new Float32Array( [ 1, 0, 0, 1, 1, 0, 0, 1, 0, 1, 0, 0.5, 0, 1, 0, 0.5 ] ),
	} ) };
	const helper = new RapierHelper( world );
	helper.update();

	return { updated: dump( helper ) };

} )();

// Octree, OctreeHelper -------------------------------------------------------

scenarios.octree = ( () => {

	// No `rotation`: see the port's side for why.
	const root = new Object3D();
	root.position.set( 0.25, - 1, 2 );
	root.quaternion.set( 0.1, 0.7, 0.1, 0.7 );
	root.scale.set( 1.5, 1.5, 1.5 );
	const floor = new Mesh( new BoxGeometry( 6, 1, 6, 3, 1, 3 ), new MeshBasicMaterial() );
	floor.position.set( 0, - 1, 0 );
	const ball = new Mesh( new SphereGeometry( 1.5, 12, 8 ).toNonIndexed(), new MeshBasicMaterial() );
	ball.position.set( 1, 1, 0 );
	const hidden = new Mesh( new SphereGeometry( 20 ), new MeshBasicMaterial() );
	hidden.layers.set( 3 );
	root.add( floor, ball, hidden );

	const octree = new Octree().fromGraphNode( root );
	const helper = new OctreeHelper( octree );
	const built = dump( helper );

	// The world position of a point in the root's space.
	const at = ( x, y, z ) => new Vector3( x, y, z ).applyMatrix4( root.matrixWorld );
	const contact = ( hit ) => hit === false ? null : { normal: hit.normal.toArray(), depth: hit.depth };

	const rays = [], spheres = [], boxes = [], capsules = [];
	for ( const [ x, y, z ] of [ [ 0, 0, 0 ], [ 1, 2.2, 0.3 ], [ - 2, - 0.4, 1 ], [ 2.9, - 0.6, - 2.8 ], [ - 1, 9, 0 ], [ 2, 1, 0.7 ] ] ) {

		const hit = octree.rayIntersect( new Ray( at( x, y + 5, z ), new Vector3( 0.05, - 1, 0.1 ).normalize() ) );
		rays.push( hit === false ? null : {
			distance: hit.distance, position: hit.position.toArray(),
			triangle: [ ...hit.triangle.a, ...hit.triangle.b, ...hit.triangle.c ],
		} );
		spheres.push( contact( octree.sphereIntersect( new Sphere( at( x, y, z ), 0.6 ) ) ) );
		const min = at( x, y, z );
		boxes.push( contact( octree.boxIntersect( new Box3( min, min.clone().addScalar( 0.7 ) ) ) ) );
		capsules.push( contact( octree.capsuleIntersect( new Capsule( at( x, y, z ), at( x, y + 1, z ), 0.35 ) ) ) );

	}

	const coarse = new Octree();
	coarse.maxLevel = 1;
	coarse.trianglesPerLeaf = 20;
	coarse.fromGraphNode( ball );
	helper.octree = coarse;
	helper.update();

	return { built, updated: dump( helper ), rays, spheres, boxes, capsules };

} )();

// ViewHelper -----------------------------------------------------------------

scenarios.view = ( () => {

	const context = new Proxy( {}, { get: () => () => {}, set: () => true } );
	globalThis.OffscreenCanvas = class {

		getContext() {

			return context;

		}

	};

	const camera = new PerspectiveCamera();
	camera.position.set( 3, 4, 5 );
	camera.lookAt( 1, 0, 0 );
	const element = { offsetWidth: 800, offsetHeight: 500, getBoundingClientRect: () => ( { left: 0, top: 0 } ) };
	const helper = new ViewHelper( camera, element );
	helper.center.set( 1, 0, 0 );

	const viewports = [];
	const renderer = {
		isWebGPURenderer: true,
		clearDepth() {},
		getViewport: ( target ) => target.set( 0, 0, 800, 500 ),
		setViewport: ( ...viewport ) => viewports.push( viewport ),
		render: ( scene, orthoCamera ) => orthoCamera.updateMatrixWorld(),
	};
	const render = () => {

		viewports.length = 0;
		helper.render( renderer );
		return viewports[ 0 ];

	};

	const corner = render();
	const stages = { built: dump( helper ), corner };
	helper.location.right = 10;
	helper.location.bottom = 20;
	stages.inset = render();
	helper.location.left = 30;
	helper.location.top = 40;
	stages.top_left = render();
	helper.location.left = null;
	helper.location.top = null;

	const pose = () => [ ...camera.position, ...camera.quaternion.toArray(), helper.animating ? 1 : 0 ];
	const clicks = [];
	// Around the widget, whose square starts at ( 662, 352 ).
	for ( let y = 0; y <= 128; y += 8 ) {

		for ( let x = 0; x <= 128; x += 8 ) {

			camera.position.set( 3, 4, 5 );
			camera.lookAt( 1, 0, 0 );
			render();
			const hit = helper.handleClick( { clientX: 662 + x, clientY: 352 + y } );
			if ( ! hit ) {

				clicks.push( null );
				continue;

			}

			if ( helper.handleClick( { clientX: 662 + x, clientY: 352 + y } ) ) throw new Error( 'a click during a turn is taken' );
			helper.update( 0.05 );
			const turning = pose();
			for ( let i = 0; i < 20; i ++ ) helper.update( 0.1 );
			if ( helper.animating ) throw new Error( 'the turn does not end' );
			clicks.push( { turning, turned: pose() } );

		}

	}

	return { ...stages, clicks };

} )();

process.stdout.write( JSON.stringify( scenarios ) + '\n' );
