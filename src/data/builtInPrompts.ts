export interface BuiltInPrompt {
  id: string
  label: string
  prompt: string
}

const SHORT_QA = `You are a senior systems engineer who specializes in local large language model (LLM) inference on consumer and workstation GPUs. Answer the question below for an audience of technically literate enthusiasts who are choosing hardware.

Question: How do GPU VRAM capacity and memory bandwidth each affect local LLM inference?

Structure your answer with these sections, using concise bullet points under each:

1. VRAM capacity
   - What must fit in VRAM: model weights at a given quantization, the KV cache, activations, and runtime overhead.
   - How context length and batch size grow the KV cache, and why long contexts can fail even when the weights fit.
   - What happens when a model spills into system RAM (partial offload), and the typical magnitude of the slowdown.

2. Memory bandwidth
   - Why token generation (decode) is usually memory-bandwidth-bound while prompt processing (prefill) is usually compute-bound.
   - A back-of-the-envelope formula for the upper bound on decode tokens per second: bandwidth divided by bytes read per token.
   - A worked example for a 8B-parameter model at 4-bit quantization on a GPU with 500 GB/s of bandwidth.

3. Interaction between the two
   - Why a card with more VRAM but less bandwidth can be slower on a small model yet the only viable option for a large one.
   - How quantization trades quality, VRAM footprint, and bandwidth demand against each other.

4. Practical guidance
   - Give three concrete rules of thumb for sizing a GPU for 7B, 13B-14B, and 30B+ class models.
   - List two common mistakes buyers make when comparing GPUs for LLM work.

Keep the whole answer factual, avoid marketing language, state any assumptions explicitly, and finish with a two-sentence summary.`

const CODE_GEN = `You are an expert TypeScript engineer who writes production-quality, well-tested code. Implement a small statistics module for analyzing frame-time data captured during game benchmarks.

Requirements:

1. Input: a readonly array of frame times in milliseconds (numbers). The array may be empty, may contain a single element, and may contain non-finite values (NaN, Infinity) that must be rejected with a descriptive error rather than silently ignored.

2. Export a function \`analyzeFrameTimes(frameTimesMs: readonly number[]): FrameTimeStats\` that returns an object with:
   - \`count\`: number of samples
   - \`mean\`: arithmetic mean (ms)
   - \`median\`: 50th percentile (ms)
   - \`p95\`: 95th percentile (ms), using linear interpolation between closest ranks
   - \`p99\`: 99th percentile (ms), using the same method
   - \`stdDev\`: sample standard deviation (n - 1 denominator; 0 when count is 1)
   - \`cv\`: coefficient of variation (stdDev / mean; 0 when mean is 0)
   - \`avgFps\`: 1000 / mean
   - \`onePercentLowFps\`: FPS corresponding to the average of the slowest 1% of frames (at least one frame)

3. Export the \`FrameTimeStats\` interface with doc comments on every field.

4. Implementation constraints:
   - Strict TypeScript: no \`any\`, no non-null assertions, no mutation of the input array.
   - Sort a copy of the data once and reuse it for every percentile.
   - Use a separate, exported, pure \`percentile(sortedAsc, p)\` helper that validates \`p\` is within 0-100.
   - Use a numerically stable approach (e.g. Welford's algorithm) for variance.
   - Keep functions small and single-purpose, and avoid external dependencies.

5. Also provide:
   - A short explanation (3-5 sentences) of why p95/p99 and 1% lows matter more than average FPS for perceived smoothness.
   - A Vitest test file covering: empty input, single element, a known small dataset with hand-computed expected values, an unsorted input, and an input containing NaN.
   - A brief note on the time and space complexity of the implementation.

Output the code in separate, clearly labelled fenced code blocks (implementation, then tests), followed by the explanation and complexity note.`

const RAG_SUMMARY = `You are a hardware documentation analyst. Read the technical specification excerpt below and produce a summary for a system integrator who must decide whether a chassis, power supply, and cooling design are adequate. Use only information stated in the document. If a value is not stated, write "Not specified" instead of guessing, and flag any internal inconsistencies you notice.

=== BEGIN DOCUMENT ===

Product: AXR-4090 Pro Workstation Accelerator Card, Revision C
Document: Integration and Thermal Design Guide, Section 2 through Section 7

2. Overview
The AXR-4090 Pro is a dual-slot, full-height, 304 mm long PCI Express 4.0 x16 accelerator card intended for rack and tower workstations. It carries 24 GB of GDDR6X memory on a 384-bit bus operating at 21 Gbps per pin, for a peak memory bandwidth of 1008 GB/s. The graphics processor contains 16384 shader cores with a base clock of 2235 MHz and a boost clock of up to 2520 MHz. The card supports FP32, FP16, BF16, INT8, and FP8 data types. Peak FP16 tensor throughput with sparsity is rated at 660 TFLOPS.

3. Electrical and Power Delivery
Total board power (TBP) is 450 W at the default power limit. The power limit can be raised to 495 W (110 percent) using the vendor utility, and lowered to 270 W (60 percent). Power is delivered through one 16-pin 12VHPWR connector, rated for 600 W at the connector, plus up to 75 W from the PCIe slot. A 16-pin to 4x 8-pin adapter is included; all four 8-pin connectors must be populated from separate PSU cables when the adapter is used. Daisy-chained (pigtail) PSU cables are not supported for this adapter.
The minimum recommended system power supply is 850 W for a single card with a high-end desktop CPU drawing up to 150 W. For two cards in the same system, the document recommends at least 1600 W with an 80 PLUS Platinum or better rating. Transient power excursions of up to 2x TBP lasting less than 100 microseconds have been observed in validation; the PSU must be ATX 3.0 compliant or tolerate 200 percent excursions for at least 100 microseconds. The 12VHPWR cable must not be bent within 35 mm of the connector, and the connector must be fully seated until the retention clip clicks.

4. Thermal Specifications
The card uses a vapor chamber heat spreader with a triple-axial-fan cooler. Maximum GPU junction temperature (Tjmax) is 90 C. The GPU begins reducing boost clocks at 83 C (thermal throttle point) and shuts down at 100 C to protect the silicon. Maximum GDDR6X memory junction temperature is 105 C, and the memory begins throttling at 95 C. The recommended ambient inlet air temperature range is 0 C to 40 C, with derating of 1.5 percent of boost clock per degree above 35 C. Relative humidity must stay between 5 and 85 percent, non-condensing.
The default fan curve holds the fans at 30 percent below 55 C and ramps linearly to 100 percent at 85 C. Under a sustained 450 W load in a 25 C ambient environment, typical measured values are 72 C GPU temperature, 84 C memory junction temperature, and 1,950 RPM fan speed, producing an acoustic level of 38 dBA at 1 m. The chassis must provide a minimum of 40 CFM of unobstructed airflow across the card. A minimum of 20 mm of clearance is required between the fans of the card and any adjacent obstruction, and 10 mm between two cards in a multi-GPU configuration; the document notes that adjacent cards with only 10 mm spacing should use the blower-style bracket kit, which is sold separately.

5. Mechanical Constraints
Card dimensions are 304 mm (length) x 137 mm (height, including bracket) x 61 mm (thickness). Weight is 2.2 kg, and the document states that an anti-sag support bracket is required for any chassis where the card is mounted horizontally. The 12VHPWR connector protrudes 35 mm above the top of the card, so a minimum of 45 mm of clearance to the side panel is required in tower chassis. The card must be secured with two M3 screws on the I/O bracket and the support bracket.

6. Firmware, Drivers, and Monitoring
Minimum supported driver version is 535.00. Resizable BAR must be enabled in system firmware for full performance, and Above 4G Decoding must be enabled. The card exposes GPU, memory, hotspot, and VRM temperatures, power draw, and fan speed through the vendor management library and through standard hardware monitoring tools. A power brake signal can be asserted by the system to force the card into a 150 W state within 1 ms.

7. Environmental and Compliance
Operating altitude is limited to 3,000 m; above 2,000 m the maximum ambient temperature must be reduced by 1 C per 300 m. Non-operating storage temperature is -40 C to 70 C. The product is certified for CE, FCC Class A, UL 62368-1, and RoHS compliance. Sustained operation at power limits above 495 W voids the warranty.

=== END DOCUMENT ===

Produce your summary using exactly these sections:

A. Hardware constraints: bullet list of physical, electrical-interface, and platform requirements (form factor, clearances, slot usage, firmware settings, driver minimums).
B. Thermal limits: a table with the columns Component, Throttle Point, Shutdown or Max Limit, and Notes. Include GPU, memory, ambient inlet, and humidity.
C. Recommended power delivery: PSU wattage for one and two cards, connector requirements, cabling rules, and transient handling.
D. Cooling and airflow requirements: required airflow, clearances, and multi-GPU considerations.
E. Risks and inconsistencies: list anything ambiguous, contradictory, or likely to cause an integration failure, and state your reasoning.
F. One-paragraph executive summary (maximum 80 words).`

const REASONING = `You are a rigorous hardware analyst. Work through the following problem step by step, showing your reasoning explicitly, and do not skip arithmetic.

Scenario:
A small studio is buying two workstation GPUs, called Card A and Card B, to run local LLM inference and Stable Diffusion-style image generation.

- Both cards have 16 GB of VRAM and the same board power of 285 W.
- Card A has 448 GB/s of memory bandwidth and supports FP16 and INT8 compute.
- Card B has 582 GB/s of memory bandwidth (about 30 percent higher), supports FP16, INT8, and native FP8 compute, and costs 22 percent more than Card A.
- Neither card supports NVLink or any fast multi-GPU interconnect.
- Workloads: (1) an 8B-parameter model quantized to 4 bits for interactive chat with an 8k context, (2) a 14B-parameter model at 8 bits that the team would like to run if it fits, and (3) image generation at 1024x1024 with a 12B-parameter diffusion transformer in FP8 or FP16.

Tasks:

1. Estimate the VRAM footprint of workload 1 and workload 2 (weights plus KV cache plus a 1.5 GB overhead). State the assumptions you make about layer count, KV heads, head dimension, and KV cache precision. Determine whether each workload fits on a 16 GB card.

2. Using the rule that decode speed is bounded by memory bandwidth divided by bytes read per generated token, compute the theoretical upper bound on decode tokens per second for workload 1 on each card. Then apply a realistic efficiency factor of 65 percent and report the expected range.

3. Explain how native FP8 support changes workload 3. Consider VRAM footprint, bandwidth, compute throughput, and any quality implications. State whether Card A can still run the workload and what the penalty would be.

4. Consider prompt processing (prefill) for a 6,000-token prompt. Explain why the 30 percent bandwidth advantage is likely to matter less here than for decode, and what compute characteristic matters instead.

5. Perform a cost-efficiency comparison: normalize performance per unit cost for decode throughput and for image generation. Show the calculation, and identify the break-even price premium at which Card B stops being the better value for workload 1.

6. Discuss at least three second-order factors not captured above, such as power and thermals, driver and software support for FP8 kernels, resale value, and future model trends.

7. Finish with a final recommendation for the studio. Include a confidence level, the single assumption that would most change your answer, and one inexpensive test the studio could run before purchasing to validate the choice.

Present the answer as numbered sections matching the tasks above, with intermediate calculations shown inline.`

export const BUILT_IN_PROMPTS: BuiltInPrompt[] = [
  {
    id: 'short-qa',
    label: 'Short QA',
    prompt: SHORT_QA,
  },
  {
    id: 'code-gen',
    label: 'Code Gen',
    prompt: CODE_GEN,
  },
  {
    id: 'rag-summary',
    label: 'RAG Summary',
    prompt: RAG_SUMMARY,
  },
  {
    id: 'reasoning',
    label: 'Reasoning',
    prompt: REASONING,
  },
]
