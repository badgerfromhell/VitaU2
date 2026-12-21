#![allow(dead_code, unused_parens)]

#[path = "../track_streamer.rs"]
mod track_streamer;

#[path = "../route_network.rs"]
mod route_network;

#[path = "../surface_height.rs"]
mod surface_height;

#[path = "../world_semantics.rs"]
mod world_semantics;

// `world_semantics` reads a texture's alpha shape since 2026-09-19, and this
// binary had not built since.
#[path = "../world_texture_decode.rs"]
mod world_texture_decode;

#[path = "../world_tpk.rs"]
mod world_tpk;

#[path = "../world_topology.rs"]
mod world_topology;

#[path = "../world.rs"]
mod world;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

const FIRST_PRIMARY: usize = 26;
const LAST_PRIMARY: usize = 280;

#[derive(Clone, Copy, Debug)]
struct Rect {
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
}

impl Rect {
    fn intersects(self, other: Self) -> bool {
        self.max_x >= other.min_x
            && other.max_x >= self.min_x
            && self.max_y >= other.min_y
            && other.max_y >= self.min_y
    }
}

#[derive(Clone, Copy, Debug)]
struct Bounds3 {
    min: [f32; 3],
    max: [f32; 3],
}

impl Bounds3 {
    fn empty() -> Self {
        Self {
            min: [f32::INFINITY; 3],
            max: [f32::NEG_INFINITY; 3],
        }
    }

    fn include(&mut self, point: [f32; 3]) {
        for axis in 0..3 {
            self.min[axis] = self.min[axis].min(point[axis]);
            self.max[axis] = self.max[axis].max(point[axis]);
        }
    }

    fn is_empty(self) -> bool {
        !self.min[0].is_finite()
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Category {
    Road,
    Terrain,
    Tunnel,
    Scenery,
}

impl Category {
    fn id(self) -> &'static str {
        match self {
            Self::Road => "road",
            Self::Terrain => "terrain",
            Self::Tunnel => "tunnel",
            Self::Scenery => "scenery",
        }
    }

    fn base_color(self) -> [f32; 3] {
        match self {
            Self::Road => [0.91, 0.68, 0.25],
            Self::Terrain => [0.28, 0.68, 0.39],
            Self::Tunnel => [0.69, 0.43, 0.88],
            Self::Scenery => [0.32, 0.63, 0.91],
        }
    }
}

#[derive(Debug)]
struct Batch {
    record_index: usize,
    section_number: i32,
    section_name: String,
    category: Category,
    color: [f32; 3],
    positions: Vec<f32>,
    normals: Vec<f32>,
}

#[derive(Debug)]
struct RouteExport {
    name: String,
    surface_positions: Vec<f32>,
    planar_positions: Vec<f32>,
}

struct SurfaceGrid {
    cell_size: f32,
    triangles: Vec<[[f32; 3]; 3]>,
    cells: HashMap<(i32, i32), Vec<usize>>,
}

impl SurfaceGrid {
    fn new(triangles: Vec<[[f32; 3]; 3]>) -> Self {
        let cell_size = 64.0f32;

        let mut cells = HashMap::<(i32, i32), Vec<usize>>::new();

        for (index, triangle) in triangles.iter().enumerate() {
            let min_x = triangle
                .iter()
                .map(|point| point[0])
                .fold(f32::INFINITY, f32::min);

            let max_x = triangle
                .iter()
                .map(|point| point[0])
                .fold(f32::NEG_INFINITY, f32::max);

            let min_y = triangle
                .iter()
                .map(|point| point[1])
                .fold(f32::INFINITY, f32::min);

            let max_y = triangle
                .iter()
                .map(|point| point[1])
                .fold(f32::NEG_INFINITY, f32::max);

            let cell_min_x = (min_x / cell_size).floor() as i32;

            let cell_max_x = (max_x / cell_size).floor() as i32;

            let cell_min_y = (min_y / cell_size).floor() as i32;

            let cell_max_y = (max_y / cell_size).floor() as i32;

            for y in cell_min_y..=cell_max_y {
                for x in cell_min_x..=cell_max_x {
                    cells.entry((x, y)).or_default().push(index);
                }
            }
        }

        Self {
            cell_size,
            triangles,
            cells,
        }
    }

    fn heights_at(&self, position: [f32; 2]) -> Vec<f32> {
        let cell = (
            (position[0] / self.cell_size).floor() as i32,
            (position[1] / self.cell_size).floor() as i32,
        );

        let mut heights = self
            .cells
            .get(&cell)
            .into_iter()
            .flatten()
            .filter_map(|index| {
                surface_height::triangle_height_at_xy(&self.triangles[*index], position)
            })
            .collect::<Vec<_>>();

        heights.sort_by(|a, b| a.total_cmp(b));

        heights.dedup_by(|a, b| (*a - *b).abs() < 0.05);

        heights
    }
}

#[derive(Debug)]
struct SectionExport {
    record_index: usize,
    section_number: i32,
    name: String,
    target: bool,
    color: [f32; 3],
    bounds: Bounds3,
    topology: Rect,
    triangles: usize,
}

#[derive(Debug)]
struct ParsedSection {
    record_index: usize,
    summary: world::SectionSummary,
}

fn transform_position(point: [f32; 3], position: [f32; 3], rotation: [[f32; 3]; 3]) -> [f32; 3] {
    [
        position[0]
            + rotation[0][0] * point[0]
            + rotation[1][0] * point[1]
            + rotation[2][0] * point[2],
        position[1]
            + rotation[0][1] * point[0]
            + rotation[1][1] * point[1]
            + rotation[2][1] * point[2],
        position[2]
            + rotation[0][2] * point[0]
            + rotation[1][2] * point[1]
            + rotation[2][2] * point[2],
    ]
}

fn triangle_normal(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f32; 3] {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let mut normal = [
        ab[1] * ac[2] - ab[2] * ac[1],
        ab[2] * ac[0] - ab[0] * ac[2],
        ab[0] * ac[1] - ab[1] * ac[0],
    ];
    let length = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
    if length > 0.000_001 {
        normal[0] /= length;
        normal[1] /= length;
        normal[2] /= length;
    } else {
        normal = [0.0, 0.0, 1.0];
    }
    normal
}

fn classify(text: &str) -> Category {
    let upper = text.to_ascii_uppercase();

    if ["TUNNEL", "TUN_", "TUBE", "UNDERPASS"]
        .iter()
        .any(|needle| upper.contains(needle))
    {
        Category::Tunnel
    } else if [
        "ROAD",
        "STREET",
        "HIGHWAY",
        "HWY",
        "ASPHALT",
        "PAVEMENT",
        "SIDEWALK",
        "BRIDGE",
        "RAMP",
        "INTERSECTION",
        "FREEWAY",
    ]
    .iter()
    .any(|needle| upper.contains(needle))
    {
        Category::Road
    } else if [
        "TERRAIN", "GROUND", "GRASS", "DIRT", "HILL", "ROCK", "LAND", "MOUNTAIN", "CLIFF", "SAND",
        "BANK", "EARTH",
    ]
    .iter()
    .any(|needle| upper.contains(needle))
    {
        Category::Terrain
    } else {
        Category::Scenery
    }
}

fn mix_color(a: [f32; 3], b: [f32; 3], amount: f32) -> [f32; 3] {
    [
        a[0] * (1.0 - amount) + b[0] * amount,
        a[1] * (1.0 - amount) + b[1] * amount,
        a[2] * (1.0 - amount) + b[2] * amount,
    ]
}

fn section_color(offset: usize, target: bool) -> [f32; 3] {
    const PALETTE: [[f32; 3]; 10] = [
        [0.95, 0.42, 0.32],
        [0.23, 0.71, 0.89],
        [0.45, 0.80, 0.38],
        [0.89, 0.66, 0.25],
        [0.71, 0.44, 0.90],
        [0.25, 0.82, 0.72],
        [0.93, 0.39, 0.67],
        [0.62, 0.72, 0.93],
        [0.79, 0.80, 0.34],
        [0.88, 0.57, 0.35],
    ];

    if target {
        [1.0, 0.83, 0.27]
    } else {
        PALETTE[offset % PALETTE.len()]
    }
}

fn resolve_target(
    directory: &track_streamer::TrackStreamer,
    selector: &str,
) -> Result<usize, String> {
    if let Some(record) = directory
        .records
        .iter()
        .find(|record| record.name.eq_ignore_ascii_case(selector))
    {
        if (FIRST_PRIMARY..=LAST_PRIMARY).contains(&record.index) {
            return Ok(record.index);
        }
        return Err(format!(
            "{} is record {}, outside primary world records {}..={}",
            record.name, record.index, FIRST_PRIMARY, LAST_PRIMARY
        ));
    }

    if let Ok(number) = selector.parse::<usize>() {
        if (FIRST_PRIMARY..=LAST_PRIMARY).contains(&number) {
            return Ok(number);
        }

        if let Some(record) = directory.records.iter().find(|record| {
            record.section_number as usize == number
                && (FIRST_PRIMARY..=LAST_PRIMARY).contains(&record.index)
        }) {
            return Ok(record.index);
        }
    }

    Err(format!(
        "unknown primary region '{selector}'; use a name such as F35, a record index, or a section number"
    ))
}

fn js_string(value: &str) -> String {
    let mut output = String::with_capacity(value.len() + 2);
    output.push('"');
    for character in value.chars() {
        match character {
            '\\' => output.push_str("\\\\"),
            '"' => output.push_str("\\\""),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            c if c.is_control() => {
                let _ = write!(output, "\\u{:04X}", c as u32);
            }
            c => output.push(c),
        }
    }
    output.push('"');
    output
}

fn write_float_array(output: &mut String, values: &[f32]) {
    output.push('[');
    for (index, value) in values.iter().enumerate() {
        if index != 0 {
            output.push(',');
        }
        let finite = if value.is_finite() { *value } else { 0.0 };
        let _ = write!(output, "{finite:.5}");
    }
    output.push(']');
}

fn write_vec3(output: &mut String, value: [f32; 3]) {
    let _ = write!(output, "[{:.5},{:.5},{:.5}]", value[0], value[1], value[2]);
}

fn write_model(
    output: &mut String,
    target_name: &str,
    target_record: Option<usize>,
    all_mode: bool,
    sections: &[SectionExport],
    batches: &[Batch],
    routes: &[RouteExport],
    bounds: Bounds3,
    texture_count: usize,
    unresolved_details: &[String],
) {
    let triangles = batches
        .iter()
        .map(|batch| batch.positions.len() / 9)
        .sum::<usize>();

    let route_surface_segments = routes
        .iter()
        .map(|route| route.surface_positions.len() / 6)
        .sum::<usize>();

    let route_planar_segments = routes
        .iter()
        .map(|route| route.planar_positions.len() / 6)
        .sum::<usize>();

    output.push_str("const MODEL={\n");
    let target_record = target_record
        .map(|record| record.to_string())
        .unwrap_or_else(|| "null".to_string());
    let _ = writeln!(
        output,
        "title:{},targetRecord:{target_record},all:{all_mode},triangles:{triangles},routeSurfaceSegments:{route_surface_segments},routePlanarSegments:{route_planar_segments},textures:{texture_count},unresolved:{},unresolvedDetails:[",
        js_string(target_name),
        unresolved_details.len(),
    );
    for (index, detail) in unresolved_details.iter().enumerate() {
        if index != 0 {
            output.push(',');
        }
        output.push_str(&js_string(detail));
    }
    output.push_str("],\n");
    output.push_str("bounds:{min:");
    write_vec3(output, bounds.min);
    output.push_str(",max:");
    write_vec3(output, bounds.max);
    output.push_str("},\nsections:[\n");

    for section in sections {
        let z_min = if section.bounds.is_empty() {
            bounds.min[2]
        } else {
            section.bounds.min[2]
        };
        let z_max = if section.bounds.is_empty() {
            bounds.max[2]
        } else {
            section.bounds.max[2]
        };
        let _ = write!(
            output,
            "{{record:{},number:{},name:{},target:{},triangles:{},color:[{:.4},{:.4},{:.4}],bounds:[{:.5},{:.5},{:.5},{:.5},{:.5},{:.5}]}},\n",
            section.record_index,
            section.section_number,
            js_string(&section.name),
            section.target,
            section.triangles,
            section.color[0],
            section.color[1],
            section.color[2],
            section.topology.min_x,
            section.topology.min_y,
            z_min,
            section.topology.max_x,
            section.topology.max_y,
            z_max,
        );
    }

    output.push_str("],\nroutes:[\n");
    for route in routes {
        let _ = write!(
            output,
            "{{name:{},surfacePositions:",
            js_string(&route.name),
        );
        write_float_array(output, &route.surface_positions);

        output.push_str(",planarPositions:");

        write_float_array(output, &route.planar_positions);

        output.push_str("},\n");
    }

    output.push_str("],\nbatches:[\n");
    for batch in batches {
        let _ = write!(
            output,
            "{{record:{},section:{},name:{},category:{},color:[{:.4},{:.4},{:.4}],positions:",
            batch.record_index,
            batch.section_number,
            js_string(&batch.section_name),
            js_string(batch.category.id()),
            batch.color[0],
            batch.color[1],
            batch.color[2],
        );
        write_float_array(output, &batch.positions);
        output.push_str(",normals:");
        write_float_array(output, &batch.normals);
        output.push_str("},\n");
    }
    output.push_str("]};\n");
}

const HTML_HEAD: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>NFSU2 Bayview PC Viewer</title>
<style>
:root{color-scheme:dark;font-family:Inter,Segoe UI,sans-serif}
*{box-sizing:border-box}html,body{width:100%;height:100%;margin:0;overflow:hidden;background:#080b10;color:#e9edf5}
#app{display:grid;grid-template-columns:310px 1fr;width:100%;height:100%}
#panel{padding:18px 16px;overflow:auto;background:linear-gradient(180deg,#151b25,#0d1118);border-right:1px solid #2c3544;box-shadow:8px 0 30px #0008;z-index:4}
h1{font-size:18px;margin:0 0 4px}h2{font-size:12px;text-transform:uppercase;letter-spacing:.11em;color:#8f9db0;margin:20px 0 9px}
.sub{font-size:12px;color:#9ca8ba;line-height:1.45}.stats{margin-top:12px;padding:10px;border-radius:8px;background:#090d13;font:12px/1.55 Consolas,monospace;color:#cbd5e4}.warning{display:none;margin-top:8px;padding:8px;border:1px solid #8f4d43;border-radius:6px;background:#351b1c;color:#ffab9d;font:11px/1.45 Consolas,monospace;white-space:pre-wrap}
.row{display:flex;gap:7px;flex-wrap:wrap}.button{border:1px solid #3a4658;background:#202938;color:#eef3fa;border-radius:6px;padding:7px 10px;cursor:pointer}.button:hover{background:#2a3648}.button:disabled{opacity:.35;cursor:default}
label.toggle{display:flex;align-items:center;gap:8px;padding:5px 0;font-size:13px;cursor:pointer}input{accent-color:#f2bb3d}
#sections label{display:grid;grid-template-columns:18px 12px 1fr auto;gap:7px;align-items:center;padding:5px 3px;border-radius:5px;font:12px Consolas,monospace}#sections label:hover{background:#ffffff0c}
.swatch{width:10px;height:10px;border-radius:3px}.target{color:#ffd663;font-weight:700}.sparse{color:#ff8c79}.count{color:#758399}#sectionSearch{width:100%;margin:8px 0;padding:7px 9px;border:1px solid #344052;border-radius:6px;background:#090d13;color:#eef3fa}
#viewport{position:relative;min-width:0}canvas{position:absolute;inset:0;width:100%;height:100%;display:block}.label{position:absolute;transform:translate(-50%,-50%);padding:2px 5px;border-radius:4px;background:#07101bcc;border:1px solid currentColor;font:11px Consolas,monospace;white-space:nowrap;pointer-events:none;text-shadow:0 1px 2px #000}.label.target{font-size:12px;background:#33260ecc}
#help{position:absolute;right:14px;bottom:12px;padding:8px 10px;border-radius:7px;background:#080c12c9;border:1px solid #2a3443;color:#aeb9c9;font-size:11px;line-height:1.5;pointer-events:none}
#error{position:absolute;left:20px;top:20px;right:20px;padding:16px;background:#531d27;border:1px solid #ff8296;border-radius:8px;display:none;z-index:10}
</style>
</head>
<body><div id="app"><aside id="panel">
<h1>NFSU2 Bayview Viewer</h1><div class="sub" id="subtitle"></div><div class="stats" id="stats"></div><div class="warning" id="unresolved"></div>
<h2>Camera</h2><div class="row"><button class="button" id="reset">Reset</button><button class="button" id="top">Top</button><button class="button" id="focus">Target</button></div>
<h2>Layers</h2><div id="layers"></div>
<h2>Sections</h2><div class="row"><button class="button" id="showAll">All</button><button class="button" id="showSparse">Sparse &lt; 50</button></div><input id="sectionSearch" type="search" placeholder="Find M26, 1326, record 185…"><label class="toggle"><input id="allSections" type="checkbox" checked> Show all</label><div id="sections"></div>
</aside><main id="viewport"><canvas id="gl"></canvas><div id="labels"></div><div id="error"></div>
<div id="help">Left drag: orbit · Right drag: pan · Wheel: zoom<br>W/A/S/D: move · Q/E: elevation · Shift: faster · R: reset</div></main></div>
<script>
"#;

const HTML_TAIL: &str = r#"
const canvas=document.getElementById('gl');
const viewport=document.getElementById('viewport');
const gl=canvas.getContext('webgl',{antialias:true,alpha:false});
const errorBox=document.getElementById('error');
function fail(message){errorBox.style.display='block';errorBox.textContent=message;throw new Error(message)}
if(!gl)fail('WebGL is unavailable in this browser. Enable hardware acceleration or try Edge/Chrome/Firefox.');

const vertexSource=`
attribute vec3 aPosition;
attribute vec3 aNormal;
uniform mat4 uViewProjection;
uniform vec3 uColor;
uniform float uLine;
varying vec3 vColor;
void main(){
  gl_Position=uViewProjection*vec4(aPosition,1.0);
  float light=max(abs(dot(normalize(aNormal),normalize(vec3(.35,-.42,.84)))),.22);
  vColor=mix(uColor*light,uColor,uLine);
}`;
const fragmentSource=`precision mediump float;varying vec3 vColor;void main(){gl_FragColor=vec4(vColor,1.0);}`;
function shader(type,source){const item=gl.createShader(type);gl.shaderSource(item,source);gl.compileShader(item);if(!gl.getShaderParameter(item,gl.COMPILE_STATUS))fail(gl.getShaderInfoLog(item));return item}
const program=gl.createProgram();gl.attachShader(program,shader(gl.VERTEX_SHADER,vertexSource));gl.attachShader(program,shader(gl.FRAGMENT_SHADER,fragmentSource));gl.linkProgram(program);if(!gl.getProgramParameter(program,gl.LINK_STATUS))fail(gl.getProgramInfoLog(program));gl.useProgram(program);
const loc={position:gl.getAttribLocation(program,'aPosition'),normal:gl.getAttribLocation(program,'aNormal'),vp:gl.getUniformLocation(program,'uViewProjection'),color:gl.getUniformLocation(program,'uColor'),line:gl.getUniformLocation(program,'uLine')};

function buffer(data){const value=gl.createBuffer();gl.bindBuffer(gl.ARRAY_BUFFER,value);gl.bufferData(gl.ARRAY_BUFFER,new Float32Array(data),gl.STATIC_DRAW);return value}
function edgeData(positions){const out=[];for(let i=0;i<positions.length;i+=9){const a=positions.slice(i,i+3),b=positions.slice(i+3,i+6),c=positions.slice(i+6,i+9);out.push(...a,...b,...b,...c,...c,...a)}return out}
for(const batch of MODEL.batches){batch.vertexBuffer=buffer(batch.positions);batch.normalBuffer=buffer(batch.normals);batch.edgeBuffer=buffer(edgeData(batch.positions));batch.vertexCount=batch.positions.length/3;batch.edgeCount=batch.positions.length/3*2;delete batch.positions;delete batch.normals}
for(const route of MODEL.routes){route.surfaceBuffer=buffer(route.surfacePositions);route.surfaceCount=route.surfacePositions.length/3;route.planarBuffer=buffer(route.planarPositions);route.planarCount=route.planarPositions.length/3;delete route.surfacePositions;delete route.planarPositions}
function boxLines(b){const [x0,y0,z0,x1,y1,z1]=b,p=[[x0,y0,z0],[x1,y0,z0],[x1,y1,z0],[x0,y1,z0],[x0,y0,z1],[x1,y0,z1],[x1,y1,z1],[x0,y1,z1]],e=[[0,1],[1,2],[2,3],[3,0],[4,5],[5,6],[6,7],[7,4],[0,4],[1,5],[2,6],[3,7]],out=[];for(const [a,c] of e)out.push(...p[a],...p[c]);return out}
for(const section of MODEL.sections){section.boxBuffer=buffer(boxLines(section.bounds));}

const categoryState={road:true,terrain:true,tunnel:true,scenery:true};
const sectionState=new Map(MODEL.sections.map(section=>[section.record,true]));
let showFaces=true,showWire=!MODEL.all,showBounds=true,showLabels=!MODEL.all,showRoutes=MODEL.routes.length>0;
document.getElementById('subtitle').textContent=MODEL.all?'Complete primary world':`Target ${MODEL.title} · record ${MODEL.targetRecord}`;
document.getElementById('stats').innerHTML=`${MODEL.sections.length} sections<br>${MODEL.triangles.toLocaleString()} placed triangles<br>${MODEL.routes.length.toLocaleString()} Free Roam route records<br>${MODEL.routeSurfaceSegments.toLocaleString()} surface / ${MODEL.routePlanarSegments.toLocaleString()} planar segments<br>${MODEL.textures} material texture hashes<br>${MODEL.unresolved} unresolved instances`;
if(MODEL.unresolvedDetails.length){const warning=document.getElementById('unresolved');warning.style.display='block';warning.textContent='Unresolved geometry:\n'+MODEL.unresolvedDetails.join('\n')}
const layerRoot=document.getElementById('layers');
const layerItems=[['road','Road-like'],['terrain','Terrain-like'],['tunnel','Tunnel-like'],['scenery','Scenery'],['routes','Free Roam routes (cyan surface / pink planar)'],['faces','Solid faces'],['wire','Triangle edges'],['bounds','Section bounds'],['labels','Section labels']];
for(const [id,label] of layerItems){const row=document.createElement('label');row.className='toggle';const input=document.createElement('input');input.type='checkbox';input.checked=id==='wire'?showWire:id==='labels'?showLabels:id==='routes'?showRoutes:true;if(id==='routes'&&!MODEL.routes.length)input.disabled=true;input.addEventListener('change',()=>{if(id in categoryState)categoryState[id]=input.checked;else if(id==='faces')showFaces=input.checked;else if(id==='wire')showWire=input.checked;else if(id==='bounds')showBounds=input.checked;else if(id==='routes')showRoutes=input.checked;else showLabels=input.checked});row.append(input,document.createTextNode(label));layerRoot.append(row)}
const sectionRoot=document.getElementById('sections'),labelsRoot=document.getElementById('labels');
for(const section of MODEL.sections){const row=document.createElement('label');if(section.target)row.classList.add('target');if(section.triangles<50)row.classList.add('sparse');row.title='Double-click to focus this section';row.addEventListener('dblclick',()=>focusSection(section));const input=document.createElement('input');input.type='checkbox';input.checked=true;input.addEventListener('change',()=>{sectionState.set(section.record,input.checked);syncAll()});const swatch=document.createElement('span');swatch.className='swatch';swatch.style.background=`rgb(${section.color.map(x=>Math.round(x*255)).join(',')})`;const name=document.createElement('span');name.textContent=`${section.triangles<50?'⚠ ':''}${section.name} / ${section.number}`;const count=document.createElement('span');count.className='count';count.textContent=section.triangles.toLocaleString();row.append(input,swatch,name,count);sectionRoot.append(row);section.checkbox=input;section.row=row;const tag=document.createElement('div');tag.className='label'+(section.target?' target':'');tag.style.color=`rgb(${section.color.map(x=>Math.round(x*255)).join(',')})`;tag.textContent=section.name;labelsRoot.append(tag);section.label=tag}
const allSections=document.getElementById('allSections');allSections.addEventListener('change',()=>{for(const section of MODEL.sections){section.checkbox.checked=allSections.checked;sectionState.set(section.record,allSections.checked)}});function syncAll(){allSections.checked=MODEL.sections.every(section=>sectionState.get(section.record))}
function setSectionVisibility(test){for(const section of MODEL.sections){const visible=test(section);section.checkbox.checked=visible;sectionState.set(section.record,visible)}syncAll()}
document.getElementById('showAll').onclick=()=>setSectionVisibility(()=>true);document.getElementById('showSparse').onclick=()=>setSectionVisibility(section=>section.triangles<50);
document.getElementById('sectionSearch').addEventListener('input',event=>{const query=event.target.value.trim().toLowerCase();for(const section of MODEL.sections)section.row.style.display=!query||section.name.toLowerCase().includes(query)||String(section.number).includes(query)||String(section.record).includes(query)?'grid':'none'});

function perspective(fov,aspect,near,far){const f=1/Math.tan(fov/2),nf=1/(near-far);return new Float32Array([f/aspect,0,0,0,0,f,0,0,0,0,(far+near)*nf,-1,0,0,2*far*near*nf,0])}
function normalize(v){const n=Math.hypot(...v)||1;return v.map(x=>x/n)}function cross(a,b){return[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]]}function dot(a,b){return a[0]*b[0]+a[1]*b[1]+a[2]*b[2]}
function lookAt(eye,center,up){const z=normalize(eye.map((x,i)=>x-center[i])),x=normalize(cross(up,z)),y=cross(z,x);return new Float32Array([x[0],y[0],z[0],0,x[1],y[1],z[1],0,x[2],y[2],z[2],0,-dot(x,eye),-dot(y,eye),-dot(z,eye),1])}
function multiply(a,b){const out=new Float32Array(16);for(let col=0;col<4;col++)for(let row=0;row<4;row++){let sum=0;for(let k=0;k<4;k++)sum+=a[k*4+row]*b[col*4+k];out[col*4+row]=sum}return out}
function project(point,matrix){const x=point[0],y=point[1],z=point[2],cx=matrix[0]*x+matrix[4]*y+matrix[8]*z+matrix[12],cy=matrix[1]*x+matrix[5]*y+matrix[9]*z+matrix[13],cw=matrix[3]*x+matrix[7]*y+matrix[11]*z+matrix[15];return[cx/cw,cy/cw,cw]}

const min=MODEL.bounds.min,max=MODEL.bounds.max,initialTarget=[(min[0]+max[0])/2,(min[1]+max[1])/2,(min[2]+max[2])/2];
const extent=Math.max(max[0]-min[0],max[1]-min[1],Math.max(40,max[2]-min[2]));
let camera={target:[...initialTarget],yaw:-.82,pitch:.72,distance:extent*1.18};const initial=JSON.parse(JSON.stringify(camera));
function reset(){camera=JSON.parse(JSON.stringify(initial))}document.getElementById('reset').onclick=reset;document.getElementById('top').onclick=()=>{camera.pitch=1.555;camera.yaw=0};
function focusSection(section){const b=section.bounds;camera.target=[(b[0]+b[3])/2,(b[1]+b[4])/2,(b[2]+b[5])/2];camera.distance=Math.max(b[3]-b[0],b[4]-b[1],60)*1.5}
const focusButton=document.getElementById('focus'),targetSection=MODEL.sections.find(x=>x.target);focusButton.disabled=!targetSection;focusButton.onclick=()=>{if(targetSection)focusSection(targetSection)};
let drag=null;canvas.addEventListener('contextmenu',event=>event.preventDefault());canvas.addEventListener('pointerdown',event=>{drag={x:event.clientX,y:event.clientY,button:event.button};canvas.setPointerCapture(event.pointerId)});canvas.addEventListener('pointerup',()=>drag=null);canvas.addEventListener('pointermove',event=>{if(!drag)return;const dx=event.clientX-drag.x,dy=event.clientY-drag.y;drag.x=event.clientX;drag.y=event.clientY;if(drag.button===0){camera.yaw-=dx*.006;camera.pitch=Math.max(-1.45,Math.min(1.555,camera.pitch+dy*.006))}else{const scale=camera.distance*.0015,right=[-Math.sin(camera.yaw),Math.cos(camera.yaw),0];for(let i=0;i<3;i++)camera.target[i]-=right[i]*dx*scale;camera.target[2]+=dy*scale}});canvas.addEventListener('wheel',event=>{event.preventDefault();camera.distance=Math.max(2,camera.distance*Math.exp(event.deltaY*.001));},{passive:false});
const keys=new Set();addEventListener('keydown',event=>{if(event.target.tagName==='INPUT')return;keys.add(event.code);if(event.code==='KeyR')reset()});addEventListener('keyup',event=>keys.delete(event.code));
function moveCamera(dt){const speed=camera.distance*.45*dt*(keys.has('ShiftLeft')||keys.has('ShiftRight')?3:1),forward=[-Math.cos(camera.yaw),-Math.sin(camera.yaw),0],right=[-Math.sin(camera.yaw),Math.cos(camera.yaw),0];for(let i=0;i<3;i++){if(keys.has('KeyW'))camera.target[i]+=forward[i]*speed;if(keys.has('KeyS'))camera.target[i]-=forward[i]*speed;if(keys.has('KeyD'))camera.target[i]+=right[i]*speed;if(keys.has('KeyA'))camera.target[i]-=right[i]*speed}if(keys.has('KeyE'))camera.target[2]+=speed;if(keys.has('KeyQ'))camera.target[2]-=speed}
function bindAttribute(location,value){gl.bindBuffer(gl.ARRAY_BUFFER,value);gl.enableVertexAttribArray(location);gl.vertexAttribPointer(location,3,gl.FLOAT,false,0,0)}
function drawLineBuffer(value,count,color){bindAttribute(loc.position,value);gl.disableVertexAttribArray(loc.normal);gl.vertexAttrib3f(loc.normal,0,0,1);gl.uniform3fv(loc.color,color);gl.uniform1f(loc.line,1);gl.drawArrays(gl.LINES,0,count)}
function resize(){const ratio=Math.min(devicePixelRatio||1,2),w=Math.floor(viewport.clientWidth*ratio),h=Math.floor(viewport.clientHeight*ratio);if(canvas.width!==w||canvas.height!==h){canvas.width=w;canvas.height=h}gl.viewport(0,0,w,h)}
let previous=performance.now();function frame(now){const dt=Math.min(.05,(now-previous)/1000);previous=now;moveCamera(dt);resize();gl.enable(gl.DEPTH_TEST);gl.depthFunc(gl.LEQUAL);gl.clearColor(.027,.039,.058,1);gl.clear(gl.COLOR_BUFFER_BIT|gl.DEPTH_BUFFER_BIT);const horizontal=camera.distance*Math.cos(camera.pitch),eye=[camera.target[0]+Math.cos(camera.yaw)*horizontal,camera.target[1]+Math.sin(camera.yaw)*horizontal,camera.target[2]+Math.sin(camera.pitch)*camera.distance],view=lookAt(eye,camera.target,[0,0,1]),projection=perspective(Math.PI/4,canvas.width/canvas.height,Math.max(.1,camera.distance/5000),camera.distance*20+extent*4),vp=multiply(projection,view);gl.uniformMatrix4fv(loc.vp,false,vp);gl.enable(gl.POLYGON_OFFSET_FILL);gl.polygonOffset(1,1);
if(showFaces){gl.uniform1f(loc.line,0);for(const batch of MODEL.batches){if(!sectionState.get(batch.record)||!categoryState[batch.category])continue;bindAttribute(loc.position,batch.vertexBuffer);bindAttribute(loc.normal,batch.normalBuffer);gl.uniform3fv(loc.color,batch.color);gl.drawArrays(gl.TRIANGLES,0,batch.vertexCount)}}
gl.disable(gl.POLYGON_OFFSET_FILL);if(showWire)for(const batch of MODEL.batches){if(sectionState.get(batch.record)&&categoryState[batch.category])drawLineBuffer(batch.edgeBuffer,batch.edgeCount,batch.color.map(x=>Math.min(1,x*1.3)))}
if(showBounds)for(const section of MODEL.sections)if(sectionState.get(section.record))drawLineBuffer(section.boxBuffer,24,section.target?[1,.86,.25]:section.color);
if(showRoutes){for(const route of MODEL.routes)if(route.surfaceCount)drawLineBuffer(route.surfaceBuffer,route.surfaceCount,[.18,1,.95]);gl.disable(gl.DEPTH_TEST);for(const route of MODEL.routes)if(route.planarCount)drawLineBuffer(route.planarBuffer,route.planarCount,[1,.23,.72]);gl.enable(gl.DEPTH_TEST)}
for(const section of MODEL.sections){const visible=showLabels&&sectionState.get(section.record),b=section.bounds,p=project([(b[0]+b[3])/2,(b[1]+b[4])/2,b[5]],vp);section.label.style.display=visible&&p[2]>0&&Math.abs(p[0])<1.2&&Math.abs(p[1])<1.2?'block':'none';section.label.style.left=`${(p[0]*.5+.5)*viewport.clientWidth}px`;section.label.style.top=`${(-p[1]*.5+.5)*viewport.clientHeight}px`}
requestAnimationFrame(frame)}requestAnimationFrame(frame);
</script></body></html>
"#;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let l4ra_path = args.next().ok_or(
        "Usage: pcviewer <L4RA.BUN> <STREAML4RA.BUN> <Y0-stream.bin> [region=F35|all] [output.html]",
    )?;
    let stream_path = args.next().ok_or("missing STREAML4RA.BUN")?;
    let _y0_path = args.next().ok_or("missing Y0-stream.bin")?;
    let selector = args.next().unwrap_or_else(|| "F35".to_string());
    let all_mode = selector.eq_ignore_ascii_case("all");

    println!("NFSU2 BAYVIEW PC VIEWER");
    println!("=======================");
    println!("Loading world files...");

    let l4ra = fs::read(&l4ra_path)?;
    let stream = fs::read(&stream_path)?;
    let directory = track_streamer::parse_track_streamer(&l4ra)?;
    let route_path = Path::new(&l4ra_path)
        .parent()
        .map(|tracks| tracks.join("ROUTESL4RA").join("RoutesFreeRoam.bin"));
    let route_network = if let Some(path) = route_path.as_ref().filter(|path| path.is_file()) {
        let bytes = fs::read(path)?;

        Some(route_network::parse_route_network(&bytes)?)
    } else {
        None
    };
    let target_record = if all_mode {
        None
    } else {
        Some(resolve_target(&directory, &selector)?)
    };
    let target_name = target_record
        .and_then(|record_index| directory.record(record_index))
        .map(|record| record.name.clone())
        .unwrap_or_else(|| "ALL".to_string());

    let mut topology = Vec::<Rect>::with_capacity(LAST_PRIMARY - FIRST_PRIMARY + 1);
    let mut parsed_sections = Vec::<ParsedSection>::with_capacity(LAST_PRIMARY - FIRST_PRIMARY + 1);
    for record_index in FIRST_PRIMARY..=LAST_PRIMARY {
        let record = directory
            .record(record_index)
            .ok_or_else(|| format!("primary record {record_index} missing"))?;
        let bytes = record.stream_slice(&stream)?;
        let header = world_topology::parse_topology_header(bytes)?;
        topology.push(Rect {
            min_x: header.bounds_min[0],
            min_y: header.bounds_min[1],
            max_x: header.bounds_max[0],
            max_y: header.bounds_max[1],
        });
        let summary = world::inspect_section(bytes, 0)?;
        if summary.section_number != record.section_number as i32 {
            return Err(format!(
                "record {} section mismatch: directory {} world {}",
                record.index, record.section_number, summary.section_number
            )
            .into());
        }
        parsed_sections.push(ParsedSection {
            record_index,
            summary,
        });
    }

    let mut solid_bank = HashMap::<u32, (usize, world::SolidSummary)>::new();
    for parsed in &parsed_sections {
        for solid in &parsed.summary.local_solids {
            solid_bank
                .entry(solid.hash)
                .or_insert_with(|| (parsed.record_index, solid.clone()));
        }
    }
    let mut auxiliary_geometry_records = 0usize;
    for record in directory.records.iter().take(FIRST_PRIMARY) {
        let bytes = record.stream_slice(&stream)?;
        let Ok(solids) = world::inspect_solids(bytes) else {
            continue;
        };
        if solids.is_empty() {
            continue;
        }
        auxiliary_geometry_records += 1;
        for solid in solids {
            solid_bank
                .entry(solid.hash)
                .or_insert((record.index, solid));
        }
    }

    let selected_indices = if let Some(target_record) = target_record {
        let target_bounds = topology[target_record - FIRST_PRIMARY];
        topology
            .iter()
            .enumerate()
            .filter(|(offset, bounds)| {
                let record_index = offset + FIRST_PRIMARY;
                record_index == target_record || target_bounds.intersects(**bounds)
            })
            .map(|(offset, _)| offset + FIRST_PRIMARY)
            .collect::<Vec<_>>()
    } else {
        (FIRST_PRIMARY..=LAST_PRIMARY).collect::<Vec<_>>()
    };

    if all_mode {
        println!(
            "Building all {} primary sections...",
            selected_indices.len()
        );
    } else {
        println!(
            "Building {} and {} resident neighbours...",
            target_name,
            selected_indices.len().saturating_sub(1)
        );
    }

    let mut sections = selected_indices
        .iter()
        .enumerate()
        .map(|(offset, &record_index)| {
            let record = directory
                .record(record_index)
                .expect("primary record exists");
            let is_target = target_record == Some(record_index);
            SectionExport {
                record_index,
                section_number: record.section_number as i32,
                name: record.name.clone(),
                target: is_target,
                color: section_color(offset, is_target),
                bounds: Bounds3::empty(),
                topology: topology[record_index - FIRST_PRIMARY],
                triangles: 0,
            }
        })
        .collect::<Vec<_>>();
    let mut batches = BTreeMap::<(usize, Category), Batch>::new();
    let mut world_bounds = Bounds3::empty();
    let mut material_texture_hashes = BTreeSet::<u32>::new();
    let mut unresolved_instances = 0usize;
    let mut unresolved_details = Vec::<String>::new();
    let mut cross_owned_instances = 0usize;

    for (section_offset, &record_index) in selected_indices.iter().enumerate() {
        let parsed_offset = record_index - FIRST_PRIMARY;
        let parsed = parsed_sections
            .get(parsed_offset)
            .ok_or("parsed section missing")?;
        if parsed.record_index != record_index {
            return Err("parsed section record order mismatch".into());
        }
        let section = &parsed.summary;
        let (meta_record_index, meta_section_number, meta_name, meta_target, meta_color) = {
            let meta = sections
                .get(section_offset)
                .ok_or("section metadata mismatch")?;
            (
                meta.record_index,
                meta.section_number,
                meta.name.clone(),
                meta.target,
                meta.color,
            )
        };
        if section.section_number != meta_section_number {
            return Err(format!(
                "resident section mismatch: region {} metadata {}",
                section.section_number, meta_section_number
            )
            .into());
        }

        for instance in &section.instances {
            let definition = section
                .scenery_defs
                .get(instance.info_index as usize)
                .ok_or("scenery instance definition index outside section")?;
            let Some((owner_record_index, solid)) = solid_bank.get(&definition.solid_hash) else {
                unresolved_instances += 1;
                unresolved_details.push(format!(
                    "{} / section {}: {} solid {:08X}",
                    meta_name, meta_section_number, definition.name, definition.solid_hash,
                ));
                continue;
            };
            if *owner_record_index != record_index {
                cross_owned_instances += 1;
            }

            for material in &solid.material_ranges {
                let end = material
                    .index_offset
                    .checked_add(material.index_count)
                    .ok_or("material range overflow")?;
                let indices = solid
                    .index_data
                    .get(material.index_offset..end)
                    .ok_or("material index range outside mesh")?;
                if indices.len() % 3 != 0 {
                    return Err("material index count is not divisible by three".into());
                }
                material_texture_hashes.insert(material.texture_hash);
                let category = classify(&format!("{} {}", definition.name, solid.name));
                let category_color = category.base_color();
                let color = if meta_target {
                    mix_color(category_color, meta_color, 0.34)
                } else {
                    mix_color(category_color, meta_color, 0.48)
                };
                let batch = batches
                    .entry((section_offset, category))
                    .or_insert_with(|| Batch {
                        record_index: meta_record_index,
                        section_number: meta_section_number,
                        section_name: meta_name.clone(),
                        category,
                        color,
                        positions: Vec::new(),
                        normals: Vec::new(),
                    });

                for triangle in indices.chunks_exact(3) {
                    let mut points = [[0.0; 3]; 3];
                    for corner in 0..3 {
                        let vertex = solid
                            .vertex_data
                            .get(triangle[corner] as usize)
                            .ok_or("triangle vertex index outside mesh")?;
                        points[corner] = transform_position(
                            vertex.position,
                            instance.position,
                            instance.rotation,
                        );
                    }
                    let normal = triangle_normal(points[0], points[1], points[2]);
                    for point in points {
                        batch.positions.extend_from_slice(&point);
                        batch.normals.extend_from_slice(&normal);
                        world_bounds.include(point);
                        sections[section_offset].bounds.include(point);
                    }
                    sections[section_offset].triangles += 1;
                }
            }
        }
    }

    if world_bounds.is_empty() {
        return Err("selected world sections produced no triangles".into());
    }

    let surface_triangles = batches
        .values()
        .filter(|batch| matches!(batch.category, Category::Road | Category::Tunnel))
        .flat_map(|batch| {
            batch
                .positions
                .chunks_exact(9)
                .map(|values| {
                    [
                        [values[0], values[1], values[2]],
                        [values[3], values[4], values[5]],
                        [values[6], values[7], values[8]],
                    ]
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();

    let surface_triangle_count = surface_triangles.len();

    let surface_grid = SurfaceGrid::new(surface_triangles);

    let selected_topology = selected_indices
        .iter()
        .map(|record_index| topology[*record_index - FIRST_PRIMARY])
        .collect::<Vec<_>>();

    let mut route_exports = Vec::<RouteExport>::new();

    let mut route_surface_points = 0usize;

    let mut route_planar_points = 0usize;

    let mut route_multilayer_points = 0usize;

    if let Some(network) = &route_network {
        for route in &network.routes {
            let mut surface_positions = Vec::<f32>::new();

            let mut planar_positions = Vec::<f32>::new();

            let mut route_heights = Vec::<Option<f32>>::with_capacity(route.points.len());

            let mut route_candidate_counts = Vec::<usize>::with_capacity(route.points.len());

            let mut previous_height = None::<f32>;

            for point in &route.points {
                let candidates = surface_grid.heights_at(point.position);

                route_candidate_counts.push(candidates.len());

                let height = surface_height::choose_continuous_height(&candidates, previous_height);

                if let Some(height) = height {
                    previous_height = Some(height);
                }

                route_heights.push(height);
            }

            for (segment_index, segment) in route.points.windows(2).enumerate() {
                let a = segment[0].position;

                let b = segment[1].position;

                let segment_bounds = Rect {
                    min_x: a[0].min(b[0]),
                    min_y: a[1].min(b[1]),
                    max_x: a[0].max(b[0]),
                    max_y: a[1].max(b[1]),
                };

                if all_mode
                    || selected_topology
                        .iter()
                        .any(|bounds| bounds.intersects(segment_bounds))
                {
                    let height_a = route_heights[segment_index];

                    let height_b = route_heights[segment_index + 1];

                    route_multilayer_points +=
                        usize::from(route_candidate_counts[segment_index] > 1)
                            + usize::from(route_candidate_counts[segment_index + 1] > 1);

                    if let (Some(height_a), Some(height_b)) = (height_a, height_b) {
                        route_surface_points += 2;

                        surface_positions.extend_from_slice(&[a[0], a[1], height_a + 0.75]);

                        surface_positions.extend_from_slice(&[b[0], b[1], height_b + 0.75]);
                    } else {
                        route_planar_points += 2;

                        planar_positions.extend_from_slice(&[a[0], a[1], 0.0]);

                        planar_positions.extend_from_slice(&[b[0], b[1], 0.0]);
                    }
                }
            }

            if !surface_positions.is_empty() || !planar_positions.is_empty() {
                route_exports.push(RouteExport {
                    name: format!("{} / {} / {}", route.name, route.district, route.route_id),
                    surface_positions,
                    planar_positions,
                });
            }
        }
    }

    let batches = batches.into_values().collect::<Vec<_>>();
    let exported_triangles = batches
        .iter()
        .map(|batch| batch.positions.len() / 9)
        .sum::<usize>();
    let output_path = args.next().map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from("target").join(format!(
            "pcviewer-{}.html",
            target_name.to_ascii_lowercase()
        ))
    });
    if let Some(parent) = output_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    let mut html = String::with_capacity(
        batches
            .iter()
            .map(|batch| batch.positions.len() + batch.normals.len())
            .sum::<usize>()
            * 9,
    );
    html.push_str(HTML_HEAD);
    write_model(
        &mut html,
        &target_name,
        target_record,
        all_mode,
        &sections,
        &batches,
        &route_exports,
        world_bounds,
        material_texture_hashes.len(),
        &unresolved_details,
    );
    html.push_str(HTML_TAIL);
    fs::write(&output_path, html)?;

    let display_path = fs::canonicalize(&output_path).unwrap_or(output_path);
    println!();
    println!(
        "Exported {} sections, {} placed triangles, and {} material texture hashes.",
        sections.len(),
        exported_triangles,
        material_texture_hashes.len()
    );
    println!(
        "Resolved {} cross-owned scenery instances; {} instances remain unresolved.",
        cross_owned_instances, unresolved_instances,
    );
    println!(
        "Global solid registry includes {} auxiliary geometry records.",
        auxiliary_geometry_records,
    );

    if let Some(path) = route_path.filter(|path| path.is_file()) {
        println!(
            "Loaded {} Free Roam route records from {} ({} visible in this view).",
            route_network
                .as_ref()
                .map(|network| { network.routes.len() })
                .unwrap_or(0),
            path.display(),
            route_exports.len(),
        );

        println!(
            "Matched {} visible route segment endpoints to {} road/tunnel surface triangles; {} remain planar and {} have multiple height candidates.",
            route_surface_points,
            surface_triangle_count,
            route_planar_points,
            route_multilayer_points,
        );
    } else {
        println!("RoutesFreeRoam.bin was not found beside L4RA.BUN; route overlay disabled.");
    }

    for detail in &unresolved_details {
        println!("UNRESOLVED: {detail}");
    }
    println!("Open in a browser:");
    println!("{}", display_path.display());
    println!();
    println!("Region selector accepted: all, name, record index, or section number.");

    Ok(())
}
