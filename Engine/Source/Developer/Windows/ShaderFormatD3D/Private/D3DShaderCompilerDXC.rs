use render_core::global::FGlobalShader;
use shader_compiler_common::{FShaderCompilerInput, mounted};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use windows::Win32::{Graphics::Direct3D::Dxc as dx, System::LibraryLoader as loader};
use windows::core as win;
use windows::core::{HSTRING, Interface, PCWSTR};

type Export = unsafe extern "system" fn() -> isize;
type Factory = unsafe extern "system" fn(
    *const win::GUID,
    *const win::GUID,
    *mut *mut std::ffi::c_void,
) -> win::HRESULT;

/// Load the SDK compiler from the same folder as the selected DXC executable.
fn factory(dxc: &Path) -> Result<Factory, String> {
    let dll = dxc
        .with_file_name("dxcompiler.dll")
        .canonicalize()
        .map_err(|e| format!("Missing DXC library: {e}"))?;
    let filename = HSTRING::from(dll.as_os_str());
    #[allow(unsafe_code)]
    // SAFETY: The SDK path is absolute and UBT retains the library until process exit.
    let module = unsafe {
        loader::LoadLibraryExW(
            &filename,
            None,
            loader::LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | loader::LOAD_LIBRARY_SEARCH_SYSTEM32,
        )
    }
    .map_err(|e| format!("DXC library load failed: {e}"))?;
    #[allow(unsafe_code)]
    // SAFETY: The named DXC export uses the documented DxcCreateInstance system ABI.
    unsafe {
        let address = loader::GetProcAddress(module, win::s!("DxcCreateInstance"))
            .ok_or("Missing DXC factory")?;
        Ok(std::mem::transmute::<Export, Factory>(address))
    }
}

/// Acquire one owned COM reference for the requested compiler interface.
fn create<T: Interface>(factory: Factory, class: &win::GUID) -> Result<T, String> {
    let mut object = std::ptr::null_mut();
    #[allow(unsafe_code)]
    // SAFETY: The factory receives the requested IID and an initialized writable out pointer.
    unsafe {
        factory(class, &T::IID, &mut object)
            .ok()
            .map_err(|e| format!("DXC factory failed: {e}"))?;
        if object.is_null() {
            return Err("Null DXC interface".into());
        }
        Ok(T::from_raw(object))
    }
}

#[windows::core::implement(dx::IDxcIncludeHandler)]
struct Includes {
    mount: PathBuf,
    utils: dx::IDxcUtils,
    paths: Arc<Mutex<Vec<String>>>,
    generated: Vec<(String, Vec<u8>)>,
}

impl dx::IDxcIncludeHandler_Impl for Includes_Impl {
    /// Resolve virtual and relative includes on demand while recording actual dependencies.
    fn LoadSource(&self, filename: &PCWSTR) -> win::Result<dx::IDxcBlob> {
        #[allow(unsafe_code)]
        // SAFETY: DXC supplies a terminated wide include name for the duration of the callback.
        let input = unsafe { filename.to_string() }
            .map_err(|_| win::Error::from_hresult(windows::Win32::Foundation::E_INVALIDARG))?;
        let clean = input.replace('\\', "/");
        let missing = || win::Error::from_hresult(win::HRESULT::from_win32(2));
        let mut parts = Vec::new();
        for segment in clean.split('/') {
            match segment {
                "" | "." => {}
                ".." if parts.len() > 1 => {
                    parts.pop();
                }
                ".." => return Err(missing()),
                _ => parts.push(segment),
            }
        }
        let name = format!("/{}", parts.join("/"));
        if let Some((_, data)) = self.generated.iter().find(|(key, _)| key == &name) {
            let size = u32::try_from(data.len())
                .map_err(|_| win::Error::from_hresult(windows::Win32::Foundation::E_INVALIDARG))?;
            #[allow(unsafe_code)]
            // SAFETY: CreateBlob copies the checked UTF-8 slice before the handler releases it.
            let blob = unsafe {
                self.utils
                    .CreateBlob(data.as_ptr().cast(), size, dx::DXC_CP_UTF8)
            }
            .map_err(|e| win::Error::new(e.code(), format!("Create {name}: {e}")))?;
            return blob
                .cast()
                .map_err(|e| win::Error::new(e.code(), format!("Cast {name}: {e}")));
        }
        let path = source_file(&self.mount, &name).map_err(|_| missing())?;
        let path = HSTRING::from(path.as_os_str());
        #[allow(unsafe_code)]
        // SAFETY: The owned filename is live and DXC allocates the returned blob.
        let file = unsafe { self.utils.LoadFile(&path, None) }
            .map_err(|e| win::Error::new(e.code(), format!("Include {name}: {e}")))?;
        self.paths
            .lock()
            .map_err(|_| win::Error::from_hresult(windows::Win32::Foundation::E_FAIL))?
            .push(name);
        file.cast()
            .map_err(|e| win::Error::new(e.code(), format!("DXC blob cast failed: {e}")))
    }
}

/// Copy initialized output while the compiler blob still owns its storage.
fn bytes(blob: &dx::IDxcBlob) -> Vec<u8> {
    #[allow(unsafe_code)]
    // SAFETY: IDxcBlob exposes a contiguous buffer valid for its advertised byte count.
    unsafe {
        let size = blob.GetBufferSize();
        if size == 0 {
            return Vec::new();
        }
        std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), size).to_vec()
    }
}

/// Feed unmodified UTF-8 shader bytes and a virtual include handler to DXC.
pub(super) fn run(
    dxc: &Path,
    mount: &Path,
    source: &[u8],
    args: &[&str],
    generated: Vec<(String, Vec<u8>)>,
) -> Result<(Vec<u8>, Vec<String>), String> {
    let make = factory(dxc).map_err(|e| format!("Compiler initialization failed: {e}"))?;
    let compiler: dx::IDxcCompiler3 = create(make, &dx::CLSID_DxcCompiler)
        .map_err(|e| format!("Compiler interface failed: {e}"))?;
    let utils =
        create(make, &dx::CLSID_DxcUtils).map_err(|e| format!("Compiler utilities failed: {e}"))?;
    let paths = Arc::new(Mutex::new(Vec::new()));
    let handler: dx::IDxcIncludeHandler = Includes {
        mount: mount.into(),
        generated,
        utils,
        paths: paths.clone(),
    }
    .into();
    let strings: Vec<_> = args.iter().map(|s| HSTRING::from(*s)).collect();
    let pointers: Vec<_> = strings.iter().map(|s| PCWSTR(s.as_ptr())).collect();
    let input = dx::DxcBuffer {
        Ptr: source.as_ptr().cast(),
        Size: source.len(),
        Encoding: dx::DXC_CP_UTF8.0,
    };
    #[allow(unsafe_code)]
    // SAFETY: The input, arguments, callback and result references remain live during synchronous compilation.
    let result = unsafe {
        let result: dx::IDxcResult = compiler
            .Compile(&input, Some(&pointers), &handler)
            .map_err(|e| format!("DXC invocation failed: {e}"))?;
        let status = result
            .GetStatus()
            .map_err(|e| format!("DXC status failed: {e}"))?;
        if status.is_err() {
            let error = result
                .GetErrorBuffer()
                .map_err(|e| format!("Missing DXC errors for {status:?}: {e}"))?;
            return Err(format!(
                "DXC {status:?}: {}",
                String::from_utf8_lossy(&bytes(&error))
            ));
        }
        result
            .GetResult()
            .map_err(|e| format!("Missing compiled object: {e}"))?
    };
    let mut deps = paths
        .lock()
        .map_err(|e| format!("Shader dependency lock failed: {e}"))?
        .clone();
    deps.sort();
    deps.dedup();
    Ok((bytes(&result), deps))
}

/// Resolve existing shader dependencies without crossing the canonical mount.
pub(super) fn source_file(mount: &Path, name: &str) -> Result<PathBuf, String> {
    let file = mounted(mount, name).map_err(|e| format!("Shader name rejected: {e}"))?;
    let target = file
        .canonicalize()
        .map_err(|e| format!("Shader resolution failed for {name}: {e}"))?;
    if !target.starts_with(mount) {
        return Err(format!("Shader outside mount: {name}"));
    }
    Ok(target)
}

/// Build a content key from the live include set reported by the DXC preprocessor.
fn fingerprint(
    mut key: FShaderCompilerInput,
    mount: &Path,
    includes: &str,
) -> Result<FShaderCompilerInput, String> {
    for name in includes.lines() {
        let path = source_file(mount, name).map_err(|e| format!("Invalid dependency: {e}"))?;
        key.file(&path)
            .map_err(|e| format!("Include fingerprint failed: {e}"))?;
    }
    Ok(key)
}

/// Link the translated depth expression to the mounted SimpleElement color permutation.
fn particle_depth_fade(module: &mut Vec<u8>) {
    module.extend_from_slice(br#"
Texture2D<float> ParticleSceneDepth : register(t1);
Texture2D<float4> ParticleMask : register(t2);
Texture2D<float4> ParticleBackground : register(t3);
Texture2D<float4> ParticleImages[4] : register(t4);
TextureCube<float4> ParticleEnvironment : register(t8);
cbuffer ParticleDepthParameters : register(b1) {
    float NearDistance; float InverseFadeDistance; float UseSubUV; float EvaluateParticle;
    float4 ParticleRect;
    float4 ParticleCode[1024];
};
float2 NextParticleTile(float4 key)
{
    uint3 data=(uint3)round(key.xyz*255);
    uint2 size=data.xy+uint2(data.z&15,data.z>>4)*256;
    float2 stepSize=rcp(float2(size)+1);
    return size.y>0 ? stepSize-float2(1,0) : float2(stepSize.x,0);
}
float4 ParticleSample(uint slot,float2 coord,float2 dx,float2 dy)
{
    if(slot==0) return InTexture.SampleGrad(InTextureSampler,coord,dx,dy);
    if(slot==1) return ParticleMask.SampleGrad(InTextureSampler,coord,dx,dy);
    return ParticleImages[min(slot-2u,3u)].SampleGrad(InTextureSampler,coord,dx,dy);
}
float3 ParticleChannel(float4 color,uint channel)
{
    if(channel==0)return color.rgb;
    return color[min(channel-1,3u)].xxx;
}
float4 EvaluateParticleMaterial(float2 uv,float4 tint,float4 key,float4 pixel,uint face)
{
    float4 header=ParticleCode[0];
    uint lengthCode=min((uint)header.x,64u);
    uint4 outputs=(uint4)ParticleCode[1];
    bool spatial=header.z>=2;
    uint base=2+lengthCode+(spatial?5:1)*(face>>1);
    float4 parameters=ParticleCode[base];
    float4 center=0,right=0,down=0;
    float3 origin=0,axis=0,eye=0;
    if(spatial){
        center=ParticleCode[base+1];
        right=ParticleCode[base+2];
        down=ParticleCode[base+3];
        origin=float3(center.w,right.w,down.w);
        axis=cross(right.xyz,down.xyz);
        float4 extent=ParticleCode[base+4];
        float2 offset=(frac(uv*extent.zw)-0.5)*extent.xy;
        float3 position=center.xyz+right.xyz*offset.x+down.xyz*offset.y;
        eye=-position*rsqrt(max(dot(position,position),1e-12));
    }
    float3 values[65];
    values[0]=0;
    [loop] for(uint n=0;n<lengthCode;++n){
        float4 op=ParticleCode[n+2];
        uint kind=(uint)op.x;
        uint3 args=(uint3)max(op.yzw,0);
        float3 a=values[min(args.x+1,n)];
        float3 b=values[min(args.y+1,n)];
        float3 c=values[min(args.z+1,n)];
        float3 value=op.yzw;
        switch(kind){
            case 3:value=float3(a[min(args.y,2u)],a[min(args.z,2u)],a[min(args.y,2u)]);break;
            case 4:value=a+b;break;
            case 5:value=a-b;break;
            case 6:value=a*b;break;
            case 7:value=a/select(abs(b)<1e-8,float3(1e-8,1e-8,1e-8),b);break;
            case 8:value=abs(a);break;
            case 9:value=saturate(a);break;
            case 10:value=lerp(a,b,c);break;
            case 11:
            case 14:{
                float2 dx=ddx(a.xy),dy=ddy(a.xy);
                float4 texel=ParticleSample(args.z,a.xy,dx,dy);
                if(((uint)header.z&1)!=0 && key.w>0 && ParticleCode[2+args.x].x==39)
                    texel=lerp(texel,ParticleSample(args.z,a.xy+NextParticleTile(key),dx,dy),key.w);
                if(kind==14){
                    float2 xy=2*texel.xy-1;
                    texel=float4(xy,sqrt(saturate(1-dot(xy,xy))),1);
                }
                value=ParticleChannel(texel,args.y);
                break;
            }
            case 12:value=float3(uv*op.yz,0);break;
            case 21:value=ceil(a);break;
            case 22:value=floor(a);break;
            case 23:value=frac(a);break;
            case 24:value=round(a);break;
            case 25:value=trunc(a);break;
            case 27:value=clamp(a,b,c);break;
            case 28:value=dot(a,b);break;
            case 29:value=op.z>0?fmod(header.y,op.z):header.y;break;
            case 32:value=a*rsqrt(max(dot(a,a),1e-20));break;
            case 33:value=pow(max(a,0),b);break;
            case 34:value=saturate((1-length(a.xy)/max(b.x,1e-5))/max(1-c.x,1e-5));break;
            case 37:value=ParticleChannel(tint,args.x);break;
            case 38:value=parameters[min(args.x,3u)];break;
            case 39:value=float3(uv,0);break;
            case 40:value=center.xyz+origin;break;
            case 41:value=eye;break;
            case 42:{
                float3 normal=a.x*right.xyz+a.y*down.xyz+a.z*axis;
                value=normal*rsqrt(max(dot(normal,normal),1e-12));
                break;
            }
            case 43:value=reflect(-eye,a);break;
            case 44:{
                float3 direction=a.xzy;
                float4 color=ParticleEnvironment.SampleGrad(InTextureSampler,direction,ddx(direction),ddy(direction));
                value=ParticleChannel(color,args.y);
                break;
            }
            case 45:value=distance(a,b);break;
            case 46:value=axis;break;
            case 47:value=origin;break;
        }
        values[n+1]=value;
    }
    float4 result=float4(values[outputs.x],outputs.y==0?1:saturate(values[outputs.y].x));
    if(outputs.w!=0){
        float3 normal=values[outputs.z];
        float2 slope=normal.xy*rsqrt(max(dot(normal,normal),1e-8));
        float2 extent=ParticleRect.zw-ParticleRect.xy;
        float2 displacement=slope*(values[outputs.w].x-1)*extent;
        if(all(abs(displacement)<1)){
            if(outputs.x!=0)return result;
            discard;
        }
        float2 shifted=pixel.xy+displacement*float2(1,-1)*(0.00046*header.w);
        uint width,height;
        ParticleBackground.GetDimensions(width,height);
        float2 bounds=float2(width,height);
        shifted=clamp(shifted,max(ParticleRect.xy,0)+0.5,min(ParticleRect.zw,bounds)-0.5);
        if(ParticleSceneDepth.Load(int3(shifted,0))>pixel.z)discard;
        float3 scene=ParticleBackground.SampleLevel(InTextureSampler,shifted/bounds,0).rgb;
        result=float4(lerp(scene,result.rgb,result.a),1);
    }
    return result;
}
float4 ParticleDepthFadePS(float2 uv:TEXCOORD0,float4 tint:TEXCOORD1,float4 key:TEXCOORD2,float4 pixel:SV_Position,uint face:SV_PrimitiveID):SV_Target0
{
    float4 result;
    if(EvaluateParticle>0){
        result=EvaluateParticleMaterial(uv,tint,key,pixel,face);
    }else{
        GammaMaskedMain(uv,tint,key,result);
        if (UseSubUV>0 && key.w>0) {
            float4 adjacent;
            GammaMaskedMain(uv+NextParticleTile(key),tint,key,adjacent);
            result=lerp(result,adjacent,key.w);
        }
    }
    if (InverseFadeDistance==0) return result;
    float opaque=ParticleSceneDepth.Load(int3(pixel.xy,0));
    float separation=NearDistance*(rcp(max(opaque,1e-20))-rcp(max(pixel.z,1e-20)));
    result.a*=saturate(separation*InverseFadeDistance);
    return result;
}
"#);
}

/// Link the uncompressed page-copy permutations to the mounted texture and depth functions.
fn card_copy_source(mount: &Path, source: &[u8]) -> Result<Vec<u8>, String> {
    let read = |name: &str| {
        let path = source_file(mount, name)
            .map_err(|e| format!("Resolve card copy shader {name}: {e}"))?;
        fs::read_to_string(&path).map_err(|e| format!("Read {}: {e}", path.display()))
    };
    let sampling = read("/Engine/Private/TextureSampleFunctions.ush")
        .map_err(|e| format!("Read texture sampling: {e}"))?;
    let depth = read("/Engine/Private/Lumen/SurfaceCache/LumenSurfaceCache.ush")
        .map_err(|e| format!("Read depth codec: {e}"))?;
    let pass =
        std::str::from_utf8(source).map_err(|e| format!("Decode surface cache copy pass: {e}"))?;
    shader_compiler_common::minifier::lumen_card_copy(pass, &sampling, depth.as_bytes())
        .map_err(|e| format!("Link surface cache copy: {e}"))
}

/// Compile a mounted global permutation and cache its actual DXC dependencies.
pub(super) fn compile(
    root: &Path,
    mount: &Path,
    dxc: &Path,
    base: &FShaderCompilerInput,
    shader: &FGlobalShader,
    editor_material: Option<&str>,
) -> Result<(), String> {
    let mount = mount
        .canonicalize()
        .map_err(|e| format!("Invalid shader mount {}: {e}", mount.display()))?;

    let path =
        source_file(&mount, shader.source).map_err(|e| format!("Shader path failed: {e}"))?;
    let source = fs::read(&path).map_err(|e| format!("Failed to load {}: {e}", path.display()))?;
    let mut args = vec![
        shader.source,
        "-T",
        shader.profile,
        "-E",
        shader.entry,
        "-HV",
        "2021",
        "-DCOMPILER_HLSL=1",
        "-DCOMPILER_DXC=1",
        "-DSM6_PROFILE=1",
    ];
    args.extend_from_slice(shader.defines);
    let mut linked = Vec::new();
    let input = match shader.profile {
        "vs_6_0" if shader.entry == "RasterizeToRectsVS" => {
            args.push("-DVERTEXSHADER=1");
            shader_compiler_common::minifier::standalone_body(&source, &["Common.ush"])
                .map_err(|e| format!("Prepare card rectangles: {e}"))?
        }
        "cs_6_0" | "cs_6_6" | "ps_6_0"
            if FGlobalShader::lumen_card_history()
                .iter()
                .any(|stage| stage.entry == shader.entry && stage.source == shader.source) =>
        {
            let pass = std::str::from_utf8(&source)
                .map_err(|e| format!("Decode Lumen scene lighting: {e}"))?;
            linked =
                shader_compiler_common::minifier::lumen_card_history(pass, shader.entry, |name| {
                    let path = source_file(&mount, name)
                        .map_err(|e| format!("Resolve lighting dependency {name}: {e}"))?;
                    fs::read_to_string(&path).map_err(|e| format!("Read {}: {e}", path.display()))
                })
                .map_err(|e| format!("Link {}: {e}", shader.entry))?;
            linked.as_slice()
        }
        "ps_6_0" if shader.entry == "LumenCardResamplePS" => {
            let pass = std::str::from_utf8(&source)
                .map_err(|e| format!("Decode mounted surface cache shader: {e}"))?;
            linked = shader_compiler_common::minifier::lumen_card_resample(pass, |name| {
                let path = source_file(&mount, name)
                    .map_err(|e| format!("Resolve card dependency {name}: {e}"))?;
                fs::read_to_string(&path).map_err(|e| format!("Read card dependency {name}: {e}"))
            })
            .map_err(|e| format!("Link material resampling: {e}"))?;
            linked.as_slice()
        }
        "cs_6_0" if shader.source == FGlobalShader::dump_texture_float().source => {
            args.push("-DCOMPUTESHADER=1");
            shader_compiler_common::minifier::standalone_body(&source, &["../Common.ush"])
                .map_err(|e| format!("Isolate GPU texture staging: {e}"))?
        }
        "ps_6_0" | "cs_6_0"
            if shader.entry == "ClearCompressedAtlasCS"
                || (shader.entry == "LumenCardCopyPS"
                    && shader.defines.contains(&"-DCOMPRESS=1")) =>
        {
            let clear = shader.entry == "ClearCompressedAtlasCS";
            args.push(if clear {
                "-DCOMPUTESHADER=1"
            } else {
                "-DPIXELSHADER=1"
            });
            let pass = std::str::from_utf8(&source)
                .map_err(|e| format!("Decode surface compression pass: {e}"))?;
            linked =
                shader_compiler_common::minifier::lumen_compressed_atlas(pass, clear, |name| {
                    let path = source_file(&mount, name)
                        .map_err(|e| format!("Resolve block compression dependency {name}: {e}"))?;
                    fs::read_to_string(&path).map_err(|e| format!("Read encoder {name}: {e}"))
                })
                .map_err(|e| format!("Link {}: {e}", shader.entry))?;
            linked.as_slice()
        }
        "ps_6_0" if shader.entry == "LumenCardCopyPS" => {
            args.push("-DPIXELSHADER=1");
            linked = card_copy_source(&mount, &source)
                .map_err(|e| format!("Build card copy shader: {e}"))?;
            linked.as_slice()
        }
        "vs_6_0" if shader.source == FGlobalShader::simple_element_vertex().source => {
            args.push("-DVERTEXSHADER=1");
            shader_compiler_common::minifier::standalone_body(&source, &["Common.ush"])
                .map_err(|e| format!("Prepare simple element vertex shader: {e}"))?
        }
        "ps_6_0" if shader.source == FGlobalShader::simple_element_masked().source => {
            args.push("-DPIXELSHADER=1");
            linked = shader_compiler_common::minifier::masked_element(&source, |name| {
                let path =
                    source_file(&mount, name).map_err(|e| format!("Resolve shader {name}: {e}"))?;
                fs::read_to_string(&path).map_err(|e| format!("Shader {}: {e}", path.display()))
            })
            .map_err(|e| format!("Masked element dependencies: {e}"))?;
            if shader.entry == FGlobalShader::particle_depth_fade().entry {
                particle_depth_fade(&mut linked);
            }
            linked.as_slice()
        }
        "ps_6_0"
            if shader.source == FGlobalShader::simple_element_hit_proxy().source
                || shader.source == FGlobalShader::simple_element_color_mask().source =>
        {
            args.push("-DPIXELSHADER=1");
            let read = |name: &str| -> Result<Vec<u8>, String> {
                let path = source_file(&mount, name).map_err(|e| format!("Resolve {name}: {e}"))?;
                fs::read(path).map_err(|e| format!("Read {name}: {e}"))
            };
            let common = read("/Engine/Private/Common.ush")
                .map_err(|e| format!("Sampling definitions: {e}"))?;
            let define = std::str::from_utf8(&common)
                .map_err(|e| format!("Decode shader definitions: {e}"))?
                .lines()
                .map(str::trim)
                .find(|line| {
                    line.split_whitespace()
                        .eq(["#define", "TS_FN(Name)", "Name"])
                })
                .ok_or("Missing default texture helper naming macro")?;
            if shader.source == FGlobalShader::simple_element_color_mask().source {
                let color = std::str::from_utf8(&common)
                    .map_err(|e| format!("Decode color definitions: {e}"))?
                    .lines()
                    .map(str::trim)
                    .find(|line| line.starts_with("#define RETURN_COLOR("))
                    .ok_or("Missing color output macro")?;
                linked.extend_from_slice(color.as_bytes());
                linked.push(b'\n');
            }
            linked.extend_from_slice(define.as_bytes());
            linked.push(b'\n');
            let sampling = read("/Engine/Private/TextureSampleFunctions.ush")
                .map_err(|e| format!("Sampling functions: {e}"))?;
            linked.extend_from_slice(
                shader_compiler_common::minifier::texture_sample_2d(&sampling)
                    .map_err(|e| format!("Resolve sampling dependency: {e}"))?,
            );
            linked.push(b'\n');
            linked.extend_from_slice(
                shader_compiler_common::minifier::standalone_body(&source, &["Common.ush"])
                    .map_err(|e| format!("Prepare simple element shader: {e}"))?,
            );
            if shader.entry == FGlobalShader::editor_arrow().entry {
                linked.extend_from_slice(b"\nfloat3 ArrowEmission(float3 VertexNormal,float3 CameraVector,float3 Tint){\n");
                linked.extend_from_slice(editor_material.unwrap_or("return Tint;").as_bytes());
                linked.extend_from_slice(br#"
}
// Recover the camera direction from perspective-correct view coordinates and reciprocal W.
float4 EditorArrowPS(float2 viewXY:TEXCOORD0,float4 normal:TEXCOORD1,float4 color:TEXCOORD2,float4 pixel:SV_Position):SV_Target0
{
    float3 toEye=-normalize(float3(viewXY/max(pixel.w,1e-6),1));
    float3 tint=select(color.rgb<=0.04045,color.rgb/12.92,pow((color.rgb+0.055)/1.055,2.4));
    return float4(ArrowEmission(normal.xyz,toEye,tint),1);
}
"#);
            }
            linked.as_slice()
        }
        "vs_6_0" => {
            args.push("-DVERTEXSHADER=1");
            shader_compiler_common::minifier::standalone_entry(&source, shader.entry)
                .map_err(|e| format!("Minify standalone vertex entry: {e}"))?
        }
        "ps_6_0" => {
            args.push("-DPIXELSHADER=1");
            source.as_slice()
        }
        "cs_6_0" if shader.source == FGlobalShader::clear_structured().source => {
            args.extend([
                "-DCOMPUTESHADER=1",
                "-DRESOURCE_TYPE=4",
                "-DENABLE_CLEAR_VALUE=1",
                "-DENABLE_BOUNDS=1",
                "-DUSE_WRAPPED_GROUP_COUNT=0",
                "-DTHREADGROUPSIZE_X=64",
                "-DTHREADGROUPSIZE_Y=1",
                "-DTHREADGROUPSIZE_Z=1",
            ]);
            shader_compiler_common::minifier::standalone_body(
                &source,
                &["Common.ush", "ComputeShaderUtils.ush"],
            )
            .map_err(|e| format!("Prune unused wrapped dispatch helpers: {e}"))?
        }
        "cs_6_0" if shader.source == FGlobalShader::copy_texture_2d().source => {
            args.push("-DCOMPUTESHADER=1");
            shader_compiler_common::minifier::standalone_body(&source, &["Common.ush"])
                .map_err(|e| format!("Isolate native texture copy permutation: {e}"))?
        }
        other => return Err(format!("Unsupported mounted profile {other}")),
    };
    let mut key = base.clone();
    key.append(input);
    for arg in &args {
        key.append(arg.as_bytes());
    }
    let output = shader.output(root);
    let deps = output.with_extension("includes");
    if deps.is_file() {
        let names =
            fs::read_to_string(&deps).map_err(|e| format!("Dependency read failed: {e}"))?;
        match fingerprint(key.clone(), &mount, &names) {
            Ok(cache)
                if cache
                    .matches(&output)
                    .map_err(|e| format!("DXIL check failed: {e}"))? =>
            {
                return Ok(());
            }
            Ok(_) => {}
            Err(error) => eprintln!("Invalidating stale shader dependencies: {error}"),
        }
    }
    let (code, paths) = run(dxc, &mount, input, &args, Vec::new())
        .map_err(|e| format!("{} compilation failed: {e}", shader.source))?;
    let names = paths.join("\n");
    let cache = fingerprint(key, &mount, &names).map_err(|e| format!("DXIL key failed: {e}"))?;
    fs::create_dir_all(output.parent().ok_or("Invalid shader cache")?)
        .map_err(|e| format!("DXIL directory failed: {e}"))?;
    fs::write(&output, &code).map_err(|e| format!("DXIL write failed: {e}"))?;
    fs::write(deps, names).map_err(|e| format!("Shader dependencies failed: {e}"))?;
    cache
        .save(&output)
        .map_err(|e| format!("DXIL cache failed: {e}"))?;
    eprintln!(
        "Compiled {}:{} ({} includes, {} bytes)",
        shader.source,
        shader.entry,
        paths.len(),
        code.len()
    );
    Ok(())
}
