struct Vertex {
    float4 position : SV_Position;
    float2 uv : TEXCOORD;
    float4 color : COLOR;
};
Vertex vs(float2 pos : POSITION, float2 uv : TEXCOORD, float4 color : COLOR) {
    Vertex v = {float4(pos, 0, 1), uv, color};
    return v;
}
Texture2D atlas;
SamplerState linearSampler;
float4 ps(Vertex v) : SV_Target {
    return v.color * atlas.Sample(linearSampler, v.uv);
}
