function onTap()
    score += 1
    if score >= 10 then
        score -= 10
        player ..= "!"
    end
end
