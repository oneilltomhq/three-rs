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
	nodeUniform8 : vec3<f32>,
	nodeUniform9 : f32,
	nodeUniform10 : f32,
	nodeUniform11 : f32
};
@binding( 0 ) @group( 1 )
var<uniform> object : objectStruct;

// vars
var<private> DiffuseColor : vec4<f32>;
var<private> dashSize : f32;
var<private> gapSize : f32;
var<private> alpha : f32;

// codes
fn tsl_mod_float( x : f32, y : f32 ) -> f32 { return x - y * floor( x / y ); }


@fragment
fn main( @location( 0 ) worldStart : vec3<f32>,
	@location( 1 ) worldEnd : vec3<f32>,
	@location( 2 ) lineDistance : f32,
	@location( 3 ) worldPos : vec4<f32>,
	@location( 4 ) nodeVarying7 : vec2<f32> ) -> OutputStruct {

	// flow
	// code

	DiffuseColor = vec4<f32>( object.nodeUniform8, 1.0 );
	DiffuseColor.w = ( DiffuseColor.w * object.nodeUniform9 );
	dashSize = object.nodeUniform10;
	gapSize = object.nodeUniform11;

	if ( ( ( nodeVarying7.y < -1.0 ) || ( nodeVarying7.y > 1.0 ) ) ) {

		discard;
		

	}


	if ( ( tsl_mod_float( lineDistance, ( dashSize + gapSize ) ) > dashSize ) ) {

		discard;
		

	}

	alpha = 1.0;
	DiffuseColor.w = ( DiffuseColor.w * alpha );

	// result

	output.color = max( vec4<f32>( DiffuseColor.xyz, DiffuseColor.w ), vec4<f32>( 0.0 ) );

	return output;

}
