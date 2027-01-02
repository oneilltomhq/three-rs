// Three.js r188 - Node System

// global
diagnostic( off, derivative_uniformity );


// directives


// structs

struct OutputStruct {
	@location( 0 ) color: vec4<f32>
};
var<private> output : OutputStruct;

// uniforms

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

// vars
var<private> DiffuseColor : vec4<f32>;
var<private> dashSize : f32;
var<private> gapSize : f32;
var<private> alpha : f32;
var<private> nodeVar5 : f32;
var<private> dlen : f32;

// codes
fn tsl_mod_float( x : f32, y : f32 ) -> f32 { return x - y * floor( x / y ); }


@fragment
fn main( @location( 0 ) lineDistance : f32,
	@location( 1 ) nodeVarying4 : vec2<f32> ) -> OutputStruct {

	// flow
	// code

	DiffuseColor = vec4<f32>( object.nodeUniform11, 1.0 );
	DiffuseColor.w = ( DiffuseColor.w * object.nodeUniform12 );
	dashSize = object.nodeUniform13;
	gapSize = object.nodeUniform14;

	if ( ( ( nodeVarying4.y < -1.0 ) || ( nodeVarying4.y > 1.0 ) ) ) {

		discard;
		

	}


	if ( ( tsl_mod_float( lineDistance, ( dashSize + gapSize ) ) > dashSize ) ) {

		discard;
		

	}

	alpha = 1.0;

	if ( ( nodeVarying4.y > 0.0 ) ) {

		nodeVar5 = ( nodeVarying4.y - 1.0 );

	} else {

		nodeVar5 = ( nodeVarying4.y + 1.0 );

	}

	let nodeConst7 = ( ( nodeVarying4.x * nodeVarying4.x ) + ( nodeVar5 * nodeVar5 ) );
	dlen = fwidth( nodeConst7 );

	if ( ( abs( nodeVarying4.y ) > 1.0 ) ) {

		alpha = ( 1.0 - smoothstep( ( 1.0 - dlen ), ( dlen + 1.0 ), nodeConst7 ) );
		

	}

	DiffuseColor.w = ( DiffuseColor.w * alpha );

	// result

	output.color = max( vec4<f32>( DiffuseColor.xyz, DiffuseColor.w ), vec4<f32>( 0.0 ) );

	return output;

}
