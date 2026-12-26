//! Write LV2 discovery metadata alongside the built native library.
#![forbid(unsafe_code)]
use rs_meter::NAME;
use rs_meter_lv2::{TIME, UI, URI};
use std::{
    env, fs,
    io::{self, ErrorKind},
    path::PathBuf,
};

fn main() -> io::Result<()> {
    let path = env::args_os()
        .nth(1)
        .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "expected LV2 bundle directory"))?;
    let root = PathBuf::from(path);
    let uri = URI.to_string_lossy();
    let ui = UI.to_string_lossy();
    let project = env!("CARGO_PKG_REPOSITORY");
    let version = env!("CARGO_PKG_VERSION_MAJOR");
    fs::write(
        root.join("manifest.ttl"),
        format!(
            r#"@prefix lv2: <http://lv2plug.in/ns/lv2core#> .
@prefix ui: <http://lv2plug.in/ns/extensions/ui#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .

<{uri}> a lv2:Plugin ; lv2:binary <{NAME}.so> ; rdfs:seeAlso <plugin.ttl> .
<{ui}> a ui:X11UI ; ui:binary <{NAME}.so> ; rdfs:seeAlso <plugin.ttl> .
"#
        ),
    )?;
    fs::write(
        root.join("plugin.ttl"),
        format!(
            r#"@prefix atom: <http://lv2plug.in/ns/ext/atom#> .
@prefix doap: <http://usefulinc.com/ns/doap#> .
@prefix lv2: <http://lv2plug.in/ns/lv2core#> .
@prefix state: <http://lv2plug.in/ns/ext/state#> .
@prefix time: <http://lv2plug.in/ns/ext/time#> .
@prefix ui: <http://lv2plug.in/ns/extensions/ui#> .
@prefix urid: <http://lv2plug.in/ns/ext/urid#> .

<{project}> a doap:Project ;
    doap:name "{NAME}" ;
    doap:release [ a doap:Version ; doap:revision "{version}" ] .

<{ui}> a ui:X11UI ;
    lv2:requiredFeature ui:parent, ui:idleInterface, <http://lv2plug.in/ns/ext/instance-access> ;
    lv2:optionalFeature ui:resize ;
    lv2:extensionData ui:idleInterface, ui:resize .

<{uri}> a lv2:Plugin, lv2:AnalyserPlugin ;
    doap:name "{NAME}" ;
    lv2:project <{project}> ;
    doap:license <https://opensource.org/license/mit/> ;
    lv2:optionalFeature urid:map, lv2:hardRTCapable ;
    lv2:extensionData state:interface ;
    ui:ui <{ui}> ;
    lv2:port
        [ a lv2:AudioPort, lv2:InputPort ; lv2:index 0 ; lv2:symbol "input_l" ; lv2:name "Input L" ],
        [ a lv2:AudioPort, lv2:InputPort ; lv2:index 1 ; lv2:symbol "input_r" ; lv2:name "Input R" ],
        [ a lv2:AudioPort, lv2:OutputPort ; lv2:index 2 ; lv2:symbol "output_l" ; lv2:name "Output L" ],
        [ a lv2:AudioPort, lv2:OutputPort ; lv2:index 3 ; lv2:symbol "output_r" ; lv2:name "Output R" ],
        [ a atom:AtomPort, lv2:InputPort ; lv2:index {TIME} ; lv2:symbol "time" ; lv2:name "Transport" ;
          lv2:portProperty lv2:connectionOptional ; atom:bufferType atom:Sequence ; atom:supports time:Position ] .
"#
        ),
    )
}
