// Resa Glass: shade the shared backdrop, never the foreground widgets.
@group(0) @binding(0) var diffuse: texture_2d<f32>;
@group(0) @binding(1) var scene: texture_2d<f32>;
@group(0) @binding(2) var linear_sampler: sampler;

struct Surface {
    @builtin(position) position: vec4f,
    @location(0) point: vec2f,
    @location(1) @interpolate(flat) rect: vec4f,
    @location(2) @interpolate(flat) optics: vec4f,
}

@vertex fn vs(@builtin(vertex_index) vertex: u32, @location(0) rect: vec4f,
              @location(1) optics: vec4f) -> Surface {
    let corner = vec2f(f32(vertex & 1u), f32(vertex >> 1u));
    // One extra texel covers bilinear reads at the frame boundary.
    let point = mix(rect.xy - 1.0, rect.zw + 1.0, corner);
    let clip = (point / optics.zw * 2.0 - 1.0) * vec2f(1.0, -1.0);
    return Surface(vec4f(clip, 0.0, 1.0), point, rect, optics);
}

@fragment fn fs(in: Surface) -> @location(0) vec4f {
    let extent = (in.rect.zw - in.rect.xy) * 0.5;
    let p = in.point - in.rect.xy - extent;
    let radius = min(in.optics.x, min(extent.x, extent.y));
    let liquid = in.optics.y;
    let q = abs(p) - extent + radius;
    let depth = max(0.0, radius - length(max(q, vec2f(0.0))) - min(max(q.x, q.y), 0.0));
    let edge = 1.0 - smoothstep(0.0, mix(3.5, 6.0, liquid), depth);
    let rim = 1.0 - smoothstep(0.1, 1.15, depth);
    let n = max(q, vec2f(0.0)) * sign(p);
    let normal = n / max(length(n), 0.001);
    let viewport = in.optics.zw;
    let uv = in.point / viewport;
    var rgb = textureSampleLevel(diffuse, linear_sampler, uv, 0.0).rgb;
    if liquid > 0.0 && edge > 0.0 {
        let bend = normal * edge * edge / viewport;
        let lens = vec3f(textureSampleLevel(scene, linear_sampler, uv - bend * 16.0, 0.0).r,
                         textureSampleLevel(scene, linear_sampler, uv - bend * 14.0, 0.0).g,
                         textureSampleLevel(scene, linear_sampler, uv - bend * 12.0, 0.0).b);
        rgb = mix(rgb, lens, edge * 0.86);
    }

    // Screen-anchored grain stays still when the cursor moves or text scrolls.
    let grain = fract(52.982 * fract(dot(floor(in.position.xy), vec2f(0.06711, 0.00584)))) - 0.5;
    let local = p / max(extent, vec2f(1.0));
    let light = clamp(dot(normal, vec2f(-0.56, -0.83)), 0.0, 1.0);
    let glint = pow(abs(dot(normal, vec2f(0.62, 0.785))), 4.0);
    let top = 0.5 - 0.5 * local.y;
    // Distinguish the toolbar by refraction, not a brighter interior.
    let shine = 0.6 * (0.018 + 0.04 * top);
    let fresnel = (0.025 + 0.095 * light + 0.045 * glint) * edge * edge;
    let lip = rim * (0.058 + 0.13 * light + 0.15 * glint);
    let reflection = shine + 0.48 * fresnel + (0.48 + 0.12 * liquid) * lip;
    rgb += vec3f(0.83, 0.92, 1.0) * reflection + grain * mix(0.038, 0.017, liquid);
    return vec4f(rgb, 1.0);
}
