
const MessageType = {
    EXTERNAL: 0,

    USER: 1,

    BOT_RESPONSE: 2,

    CONTINUE: 3,

    SUGGESTION: 4,

    CONTEXT_CHANGE: 5
};

function getMessageTypeName(type) {
    const names = {
        0: 'EXTERNAL',
        1: 'USER',
        2: 'BOT_RESPONSE',
        3: 'CONTINUE',
        4: 'SUGGESTION',
        5: 'CONTEXT_CHANGE'
    };
    return names[type] || 'UNKNOWN';
}

function isBotResponse(message) {
    return message && message.message_type === MessageType.BOT_RESPONSE;
}

function isUserMessage(message) {
    return message && message.message_type === MessageType.USER;
}

function isContextChange(message) {
    return message && message.message_type === MessageType.CONTEXT_CHANGE;
}

function isSuggestion(message) {
    return message && message.message_type === MessageType.SUGGESTION;
}

if (typeof module !== 'undefined' && module.exports) {
    module.exports = {
        MessageType,
        getMessageTypeName,
        isBotResponse,
        isUserMessage,
        isContextChange,
        isSuggestion
    };
}

if (typeof window !== 'undefined') {
    window.MessageType = MessageType;
    window.getMessageTypeName = getMessageTypeName;
    window.isBotResponse = isBotResponse;
    window.isUserMessage = isUserMessage;
    window.isContextChange = isContextChange;
    window.isSuggestion = isSuggestion;
}
