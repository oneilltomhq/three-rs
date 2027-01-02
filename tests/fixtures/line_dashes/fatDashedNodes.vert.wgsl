// Three.js r188 - Node System

// directives


// structs


// uniforms

struct renderStruct {
	nodeUniform10 : f32,
	nodeUniform8 : vec4<f32>,
	cameraProjectionMatrix : mat4x4<f32>,
	cameraViewMatrix : mat4x4<f32>,
	cameraWorldMatrix : mat4x4<f32>,
	cameraProjectionMatrixInverse : mat4x4<f32>
};
@binding( 0 ) @group( 0 )
var<uniform> render : renderStruct;

struct objectStruct {
	nodeUniform1 : mat4x4<f32>,
	nodeUniform5 : mat4x4<f32>,
	nodeUniform6 : f32,
	nodeUniform7 : f32,
	nodeUniform9 : f32,
	nodeUniform11 : vec3<f32>,
	nodeUniform12 : f32,
	nodeUniform13 : f32,
	nodeUniform14 : f32
};
@binding( 0 ) @group( 1 )
var<uniform> object : objectStruct;

// varyings

struct VaryingsStruct {
	@location( 0 ) lineDistance : f32,
	@location( 1 ) nodeVarying4 : vec2<f32>,
	@builtin( position ) builtinClipSpace : vec4<f32>
};
var<private> varyings : VaryingsStruct;

// vars
var<private> modelViewMatrix : mat4x4<f32>;
var<private> start : vec4<f32>;
var<private> end : vec4<f32>;
var<private> distanceStart : f32;
var<private> distanceEnd : f32;
var<private> nodeVar0 : f32;
var<private> nodeVar1 : vec2<f32>;
var<private> nodeVar2 : vec4<f32>;
var<private> offset : vec2<f32>;
var<private> nodeVar3 : vec2<f32>;
var<private> nodeVar4 : vec4<f32>;
var<private> positionLocal : vec3<f32>;
var<private> VERTEX_v_modelViewProjection : vec4<f32>;
var<private> v_positionView : vec3<f32>;

// codes
fn fn133 ( start : vec4<f32>, end : vec4<f32> ) -> f32 {

	var nodeVar0 : f32;


	if ( ( render.cameraProjectionMatrix[ 2u ][ 2u ] > 0.0 ) ) {

		nodeVar0 = ( ( - render.cameraProjectionMatrix[ 3u ][ 2u ] ) / ( render.cameraProjectionMatrix[ 2u ][ 2u ] + 1.0 ) );

	} else {

		nodeVar0 = ( ( render.cameraProjectionMatrix[ 3u ][ 2u ] * -0.5 ) / render.cameraProjectionMatrix[ 2u ][ 2u ] );

	}


	return ( ( nodeVar0 - start.z ) / ( end.z - start.z ) );

}




@vertex
fn main( @location( 0 ) position : vec3<f32>,
	@location( 1 ) instanceStart : vec3<f32>,
	@location( 2 ) instanceEnd : vec3<f32>,
	@location( 3 ) instanceDistanceStart : f32,
	@location( 4 ) instanceDistanceEnd : f32,
	@location( 5 ) uv : vec2<f32> ) -> VaryingsStruct {

	// flow
	// code

	positionLocal = position;
	modelViewMatrix = ( render.cameraViewMatrix * object.nodeUniform5 );
	start = ( modelViewMatrix * vec4<f32>( instanceStart, 1.0 ) );
	end = ( modelViewMatrix * vec4<f32>( instanceEnd, 1.0 ) );
	distanceStart = instanceDistanceStart;
	distanceEnd = instanceDistanceEnd;

	if ( ( render.cameraProjectionMatrix[ 2u ][ 3u ] == -1.0 ) ) {


		if ( ( ( start.z < 0.0 ) && ( end.z > 0.0 ) ) ) {

			let nodeConst0 = fn133( start, end );
			end = vec4<f32>( mix( start.xyz, end.xyz, nodeConst0 ), end.w );
			distanceEnd = mix( distanceStart, distanceEnd, nodeConst0 );
			

		} else {


			if ( ( ( end.z < 0.0 ) && ( start.z >= 0.0 ) ) ) {

				let nodeConst1 = fn133( end, start );
				start = vec4<f32>( mix( end.xyz, start.xyz, nodeConst1 ), start.w );
				distanceStart = mix( distanceEnd, distanceStart, nodeConst1 );
				

			}

			

		}

		

	}


	if ( ( position.y < 0.5 ) ) {

		let nodeConst2 = object.nodeUniform6;
		nodeVar0 = ( nodeConst2 * distanceStart );

	} else {

		let nodeConst2 = object.nodeUniform6;
		nodeVar0 = ( nodeConst2 * distanceEnd );

	}

	varyings.lineDistance = ( nodeVar0 + object.nodeUniform7 );
	let nodeConst3 = ( render.cameraProjectionMatrix * end );
	let nodeConst4 = ( render.cameraProjectionMatrix * start );
	nodeVar1 = ( ( nodeConst3.xyz / vec3<f32>( nodeConst3.w ) ).xy - ( nodeConst4.xyz / vec3<f32>( nodeConst4.w ) ).xy );
	let nodeConst5 = ( render.nodeUniform8.z / render.nodeUniform8.w );
	nodeVar1.x = ( nodeVar1.x * nodeConst5 );
	nodeVar1 = normalize( nodeVar1 );
	nodeVar2 = vec4<f32>( 0.0, 0.0, 0.0, 1.0 );
	offset = vec2<f32>( nodeVar1.y, ( - nodeVar1.x ) );
	nodeVar1.x = ( nodeVar1.x / nodeConst5 );
	offset.x = ( offset.x / nodeConst5 );

	if ( ( position.x < 0.0 ) ) {

		nodeVar3 = ( - offset );

	} else {

		nodeVar3 = offset;

	}

	offset = nodeVar3;

	if ( ( position.y < 0.0 ) ) {

		offset = ( offset - nodeVar1 );
		

	} else {


		if ( ( position.y > 1.0 ) ) {

			offset = ( offset + nodeVar1 );
			

		}

		

	}

	offset = ( offset * vec2<f32>( object.nodeUniform9 ) );
	offset = ( offset / vec2<f32>( ( render.nodeUniform8.w / render.nodeUniform10 ) ) );

	if ( ( position.y < 0.5 ) ) {

		nodeVar4 = nodeConst4;

	} else {

		nodeVar4 = nodeConst3;

	}

	nodeVar2 = nodeVar4;
	offset = ( offset * vec2<f32>( nodeVar2.w ) );
	nodeVar2 = ( nodeVar2 + vec4<f32>( offset, 0.0, 0.0 ) );
	let nodeConst6 = ( render.cameraProjectionMatrixInverse * nodeVar2 );
	positionLocal = ( ( object.nodeUniform1 * render.cameraWorldMatrix ) * vec4<f32>( ( nodeConst6.xyz / vec3<f32>( nodeConst6.w ) ), 1.0 ) ).xyz;
	varyings.nodeVarying4 = uv;
	v_positionView = ( modelViewMatrix * vec4<f32>( positionLocal, 1.0 ) ).xyz;
	VERTEX_v_modelViewProjection = ( render.cameraProjectionMatrix * vec4<f32>( v_positionView, 1.0 ) );

	// result

	varyings.builtinClipSpace = VERTEX_v_modelViewProjection;

	return varyings;

}
