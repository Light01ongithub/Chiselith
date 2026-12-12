cbuffer AsciiParams : register(b0) {
    float2 screen_size;
    float2 cell_size;
    float2 media_size;
    float2 rot_fit;     // x: rotation (0..3), y: fit_mode (0=Cover, 1=Contain, 2=Stretch)
    float4 fg_color;    // rgb: mono glyph color, a: color_mode (0=TrueColor, 1=Mono)
    float4 bg_color;    // rgb: background color, a: glyph_count
    float4 tone;        // x: brightness, y: contrast
};

Texture2D<float4> mediaTex : register(t0);
Texture2D<float> glyphTex : register(t1);

struct PSInput {
    float4 pos : SV_Position;
};

PSInput vs_main(uint vid : SV_VertexID) {
    PSInput o;
    float2 uv = float2((vid << 1) & 2, vid & 2);
    o.pos = float4(uv * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0);
    return o;
}

float4 ps_main(PSInput input) : SV_Target {
    uint px = (uint)input.pos.x;
    uint py = (uint)input.pos.y;
    uint cw = max((uint)cell_size.x, 1u);
    uint ch = max((uint)cell_size.y, 1u);
    uint cx = px / cw;
    uint cy = py / ch;
    uint rx = px - cx * cw;
    uint ry = py - cy * ch;

    float center_u = ((float)(cx * cw) + (float)cw * 0.5) / max(screen_size.x, 1.0);
    float center_v = ((float)(cy * ch) + (float)ch * 0.5) / max(screen_size.y, 1.0);

    uint rot = (uint)(rot_fit.x + 0.5);
    uint fit = (uint)(rot_fit.y + 0.5);
    float eff_w = (rot == 1u || rot == 3u) ? media_size.y : media_size.x;
    float eff_h = (rot == 1u || rot == 3u) ? media_size.x : media_size.y;

    float mu = center_u;
    float mv = center_v;
    if (fit != 2u) {
        float screen_aspect = screen_size.x / max(screen_size.y, 1.0);
        float media_aspect = max(eff_w, 1.0) / max(eff_h, 1.0);
        float2 scale_uv = float2(1.0, 1.0);
        if (fit == 0u) {
            if (media_aspect > screen_aspect) scale_uv.x = screen_aspect / media_aspect;
            else scale_uv.y = media_aspect / screen_aspect;
        } else {
            if (media_aspect > screen_aspect) scale_uv.y = media_aspect / screen_aspect;
            else scale_uv.x = screen_aspect / media_aspect;
        }
        mu = (center_u - 0.5) * scale_uv.x + 0.5;
        mv = (center_v - 0.5) * scale_uv.y + 0.5;
    }

    if (mu < 0.0 || mu > 1.0 || mv < 0.0 || mv > 1.0) {
        return float4(bg_color.rgb, 1.0);
    }

    uint ew = max((uint)eff_w, 1u);
    uint eh = max((uint)eff_h, 1u);
    uint ex = min((uint)(mu * (float)ew), ew - 1u);
    uint ey = min((uint)(mv * (float)eh), eh - 1u);

    uint mw = max((uint)media_size.x, 1u);
    uint mh = max((uint)media_size.y, 1u);
    uint sx = ex;
    uint sy = ey;
    if (rot == 1u) {
        sx = ey;
        sy = mh - 1u - ex;
    } else if (rot == 2u) {
        sx = mw - 1u - ex;
        sy = mh - 1u - ey;
    } else if (rot == 3u) {
        sx = mw - 1u - ey;
        sy = ex;
    }

    float3 sample_rgb = mediaTex.Load(int3((int)sx, (int)sy, 0)).rgb;
    float luma = dot(sample_rgb, float3(0.2126, 0.7152, 0.0722));
    float adj = saturate((luma - 0.5) * tone.y + 0.5 + tone.x);
    uint glyph_count = max((uint)bg_color.w, 1u);
    uint g_idx = min((uint)floor(adj * (float)glyph_count), glyph_count - 1u);

    float cov = glyphTex.Load(int3((int)(g_idx * cw + rx), (int)ry, 0)).r;
    float3 fg_rgb = (fg_color.w < 0.5)
        ? saturate((sample_rgb - 0.5) * tone.y + 0.5 + tone.x)
        : fg_color.rgb;
    return float4(lerp(bg_color.rgb, fg_rgb, cov), 1.0);
}
