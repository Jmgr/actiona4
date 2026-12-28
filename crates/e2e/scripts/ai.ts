assertEq(typeof ai.text, "function", "ai.text should be registered");
assertEq(typeof ai.image, "function", "ai.image should be registered");
assertEq(typeof ai.json, "function", "ai.json should be registered");
assertEq(typeof ai.number, "function", "ai.number should be registered");
assertEq(String(AiProvider.OpenAI), "OpenAI", "OpenAI provider spelling");
assertEq(String(AiProvider.Anthropic), "Anthropic", "Anthropic provider spelling");
assertEq(String(AiProvider.Gemini), "Gemini", "Gemini provider spelling");
assertEq(String(AiProvider.Groq), "Groq", "Groq provider spelling");
assertEq(String(AiProvider.DeepSeek), "DeepSeek", "DeepSeek provider spelling");
assertEq(String(AiProvider.XAI), "XAI", "XAI provider spelling");
assertEq(String(AiProvider.Mistral), "Mistral", "Mistral provider spelling");
assertEq(String(AiProvider.OpenRouter), "OpenRouter", "OpenRouter provider spelling");
assertEq(String(AiProvider.LMStudio), "LMStudio", "LM Studio provider spelling");
assertEq(String(AiProvider.LlamaCpp), "LlamaCpp", "llama.cpp provider spelling");
assertEq(String(AiProvider.Ollama), "Ollama", "Ollama provider spelling");
assertEq(String(AiProvider.OpenAICompatible), "OpenAICompatible", "OpenAICompatible provider spelling");
assertEq(String(AiScope.Local), "Local", "local scope");
assertEq(String(AiScope.Any), "Any", "automatic scope");
assertEq(String(AiScope.Cloud), "Cloud", "cloud scope");

// Never contact a provider, even if the user has configured a default account.
const controller = new AbortController();
controller.abort();
const options: AiOptions = { signal: controller.signal, timeout: "5s" };
const answer: ProgressTask<AiResult<string>, AiProgress> = ai.text("Cancelled", { ...options, scope: AiScope.Cloud });
assertEq(typeof answer[Symbol.asyncIterator], "function", "text supports progress iteration");
await assertRejectsContains(() => answer, "Cancelled", "text respects an aborted signal");
const imageOptions: AiImageOptions = {
    ...options,
    provider: AiProvider.XAI,
    aspectRatio: AiImageAspectRatio.Portrait,
    size: "2K",
    quality: "medium",
};
const imageTask: Task<AiResult<Image>> = ai.image("Cancelled", imageOptions);
assertEq(Symbol.asyncIterator in imageTask, false, "image generation does not stream");
await assertRejectsContains(() => imageTask, "Cancelled", "image respects an aborted signal");
const jsonOptions: AiJsonOptions = {
    ...options,
    schema: { type: "object", properties: { title: { type: "string" } } },
    nativeSchema: true,
};
const structured: Task<AiResult<Record<string, unknown> | unknown[] | string | number | boolean | null>> =
    ai.json("Cancelled", jsonOptions);
assertEq(Symbol.asyncIterator in structured, false, "JSON does not stream");
await assertRejectsContains(() => structured, "Cancelled", "JSON respects an aborted signal");
const amount: Task<AiResult<number>> = ai.number("Cancelled", {
    ...options,
    provider: AiProvider.OpenAI,
    account: "Work",
    model: "test-model",
    systemInstructions: "Use metres.",
    temperature: 0.25,
    maxOutputTokens: 50,
});
assertEq(Symbol.asyncIterator in amount, false, "number does not stream");
amount.cancel();
await assertRejectsContains(() => amount, "Cancelled", "number respects cancellation");
await assertRejectsContains(
    () => ai.text("Invalid", { ...options, account: "Work" }),
    "requires a provider",
    "a named account needs a provider",
);
await assertRejectsContains(
    () => ai.number("Invalid", { ...options, provider: AiProvider.Gemini, scope: AiScope.Any }),
    "provider and scope",
    "provider and scope are mutually exclusive",
);
await assertRejectsContains(
    () => ai.text("Invalid", { ...options, maxOutputTokens: 1.5 }),
    "positive integer",
    "fractional token limits must not be truncated",
);
